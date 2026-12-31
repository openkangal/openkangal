// SPDX-License-Identifier: AGPL-3.0-or-later
//! The lines, circles, arcs and curves of the views of a drawing
//! (docs/design/drafting.md, "17. A drawing by its things"): `list_subs` of a
//! view gives them all, `find_subs` those that match. Places are millimetres
//! of the sheet, lengths and radii those of the model.

use super::{number, Args, RADIUS_TOLERANCE};
use crate::state::{num, v2};
use kangal_core::doc::FeatureId;
use kangal_core::drawing::{CachedMarkKind, CachedPrim, View};
use kangal_core::drawing_dim::{nearest, RefPoint};
use kangal_core::session::Session;
use kangal_core::view_parts::{point_of, PartKind, PartName};
use kangal_core::DVec2;
use serde_json::{json, Value};

const TYPES: [&str; 4] = ["line", "circle", "arc", "curve"];
/// The filters that a view knows.
const FILTERS: [&str; 10] = [
    "feature",
    "kind",
    "type",
    "radius",
    "radius_tolerance",
    "radius_min",
    "radius_max",
    "near",
    "within",
    "limit",
];

fn type_of(prim: &CachedPrim) -> &'static str {
    match prim {
        CachedPrim::Line { .. } => "line",
        CachedPrim::Circle { .. } => "circle",
        CachedPrim::Arc { .. } => "arc",
        CachedPrim::Polyline { .. } => "curve",
    }
}

fn radius_of(prim: &CachedPrim) -> Option<f64> {
    match prim {
        CachedPrim::Circle { radius, .. } | CachedPrim::Arc { radius, .. } => Some(*radius),
        _ => None,
    }
}

/// A part of a view with its line.
struct Drawn<'a> {
    name: PartName,
    prim: &'a CachedPrim,
    row: Value,
}

fn word(kind: PartKind) -> String {
    kind.word().to_lowercase()
}

/// Part `name` of `v`, drawn as `prim`: what it is and where it lies.
fn drawn<'a>(v: &View, name: PartName, prim: &'a CachedPrim) -> Drawn<'a> {
    let mut row = json!({
        "kind": word(name.kind),
        "index": name.index,
        "name": name.to_string(),
        "type": type_of(prim),
    });
    for (key, which) in [
        ("start", RefPoint::Start),
        ("end", RefPoint::End),
        ("middle", RefPoint::Mid),
        ("center", RefPoint::Center),
        ("left", RefPoint::Left),
        ("right", RefPoint::Right),
        ("bottom", RefPoint::Bottom),
        ("top", RefPoint::Top),
    ] {
        if let Some(p) = point_of(prim, which) {
            row[key] = v2(v.to_sheet(p));
        }
    }
    if let CachedPrim::Line { a, b } = prim {
        let long = DVec2::from_array(*a).distance(DVec2::from_array(*b));
        row["length"] = num(long);
    }
    if let Some(r) = radius_of(prim) {
        row["radius"] = num(r);
    }
    Drawn { name, prim, row }
}

/// All parts of `v`, in the order of their names.
fn parts(v: &View) -> Vec<Drawn<'_>> {
    let mut out = Vec::new();
    for (kind, edges) in [
        (PartKind::Edge, &v.cache.edges),
        (PartKind::Thread, &v.cache.threads),
    ] {
        for (index, e) in edges.iter().enumerate() {
            let mut part = drawn(v, PartName::whole(kind, index), &e.prim);
            part.row["visible"] = json!(e.visible);
            if e.source.is_none() {
                // Comes from no edge of the 3D: no click takes it.
                part.row["clickable"] = json!(false);
            }
            out.push(part);
        }
    }
    for (index, m) in v.cache.marks.iter().enumerate() {
        let Some(line) = m.lines.first() else {
            continue;
        };
        let mut part = drawn(v, PartName::whole(PartKind::Axis, index), line);
        part.row["mark"] = json!(match m.kind {
            CachedMarkKind::Axis => "axis",
            CachedMarkKind::Center => "center",
            CachedMarkKind::Bend => "bend",
        });
        part.row["center"] = v2(v.to_sheet(DVec2::from_array(m.center)));
        out.push(part);
    }
    out
}

fn view_of(s: &Session, id: FeatureId) -> Result<&View, String> {
    let d = s.cx.doc.drawing().ok_or("the document is no drawing")?;
    let view = d.view(id.0).map(|(_, v)| v);
    view.ok_or_else(|| "only a view has lines and circles: give the name or id of one".into())
}

/// `list_subs` of view `id`.
pub fn list(s: &Session, id: FeatureId) -> Result<Value, String> {
    let v = view_of(s, id)?;
    let mut out = json!({
        "feature": v.name, "kind": "view", "edges": [], "threads": [], "axes": [],
    });
    for part in parts(v) {
        let list = match part.name.kind {
            PartKind::Edge => "edges",
            PartKind::Thread => "threads",
            PartKind::Axis => "axes",
        };
        if let Some(rows) = out[list].as_array_mut() {
            rows.push(part.row);
        }
    }
    Ok(out)
}

/// `[x, y]` or `{x, y}`, sheet mm.
fn point(v: &Value, key: &str) -> Result<DVec2, String> {
    let of = |v: Option<&Value>| v.and_then(Value::as_f64).filter(|c| c.is_finite());
    let p = match v {
        Value::Array(a) if a.len() == 2 => (of(a.first()), of(a.get(1))),
        Value::Object(o) => (of(o.get("x")), of(o.get("y"))),
        _ => (None, None),
    };
    match p {
        (Some(x), Some(y)) => Ok(DVec2::new(x, y)),
        _ => Err(format!("in a drawing '{key}' is [x, y], mm of the sheet")),
    }
}

/// What `find_subs` asks of the parts of a view.
struct Wanted {
    kind: Option<PartKind>,
    types: Vec<String>,
    /// From and to, mm of the model.
    radius: Option<(f64, f64)>,
    near: Option<DVec2>,
    /// The middle lies in this box.
    within: Option<(DVec2, DVec2)>,
    limit: usize,
}

impl Wanted {
    fn read(args: &Args) -> Result<Wanted, String> {
        let given = |key: &str| args.get(key).filter(|v| !v.is_null());
        let unknown = args.iter().find(|(key, v)| {
            !v.is_null() && *key != "document" && !FILTERS.contains(&key.as_str())
        });
        if let Some((key, _)) = unknown {
            return Err(format!(
                "'{key}' is no filter for the views of a drawing; these are: {}",
                FILTERS.join(", ")
            ));
        }
        let kind = match given("kind").and_then(Value::as_str) {
            None => None,
            Some(text) => {
                let known = PartKind::ALL.into_iter().find(|k| word(*k) == text);
                Some(known.ok_or("in a drawing 'kind' is edge, thread or axis")?)
            }
        };
        let types: Vec<String> = match given("type") {
            None => Vec::new(),
            Some(Value::String(one)) => vec![one.clone()],
            Some(list) => serde_json::from_value(list.clone())
                .map_err(|_| "'type' must be a type name or a list of them")?,
        };
        if let Some(t) = types.iter().find(|t| !TYPES.contains(&t.as_str())) {
            return Err(format!(
                "unknown type '{t}'; in a drawing: {}",
                TYPES.join(", ")
            ));
        }
        let radius = match (number(args, "radius")?, number(args, "radius_min")?) {
            (Some(r), _) => {
                let tol = number(args, "radius_tolerance")?.unwrap_or(RADIUS_TOLERANCE);
                Some((r - tol, r + tol))
            }
            (None, least) => match (least, number(args, "radius_max")?) {
                (None, None) => None,
                (least, most) => Some((least.unwrap_or(0.0), most.unwrap_or(f64::INFINITY))),
            },
        };
        let within = match given("within") {
            None => None,
            Some(b) => {
                let corner = |key: &str| point(&b[key], &format!("within.{key}"));
                let (a, c) = (corner("min")?, corner("max")?);
                Some((a.min(c), a.max(c)))
            }
        };
        let limit = match given("limit") {
            None => usize::MAX,
            Some(v) => v.as_u64().ok_or("'limit' must be a non-negative integer")? as usize,
        };
        Ok(Wanted {
            kind,
            types,
            radius,
            near: given("near").map(|v| point(v, "near")).transpose()?,
            within,
            limit,
        })
    }

    fn takes(&self, v: &View, part: &Drawn) -> bool {
        let kind = self.kind.is_none_or(|k| k == part.name.kind);
        let types = self.types.is_empty() || self.types.iter().any(|t| t == type_of(part.prim));
        let radius = self.radius.is_none_or(|(least, most)| {
            radius_of(part.prim).is_some_and(|r| r >= least && r <= most)
        });
        let within = self.within.is_none_or(|(lo, hi)| {
            let middle = point_of(part.prim, RefPoint::Mid);
            let middle = middle.or_else(|| point_of(part.prim, RefPoint::Center));
            middle.is_some_and(|p| {
                let p = v.to_sheet(p);
                p.cmpge(lo).all() && p.cmple(hi).all()
            })
        });
        kind && types && radius && within
    }
}

/// `find_subs` in a drawing: over view `view`, or all of the active sheet.
pub fn find(s: &Session, args: &Args, view: Option<FeatureId>) -> Result<Value, String> {
    let wanted = Wanted::read(args)?;
    let d = s.cx.doc.drawing().ok_or("the document is no drawing")?;
    let views: Vec<&View> = match view {
        Some(id) => vec![view_of(s, id)?],
        None => d.active().views.iter().collect(),
    };
    let mut found: Vec<(f64, Value)> = Vec::new();
    for v in views {
        for mut part in parts(v).into_iter().filter(|p| wanted.takes(v, p)) {
            part.row["feature"] = json!(v.name);
            let mut off = 0.0;
            if let Some(p) = wanted.near {
                off = nearest(part.prim, v.from_sheet(p)).0 * v.scale;
                part.row["distance"] = num(off);
            }
            found.push((off, part.row));
        }
    }
    // Stable: without 'near' the order of the names stays.
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    let count = found.len();
    let rows = found.into_iter().take(wanted.limit).map(|(_, row)| row);
    Ok(json!({"count": count, "matches": rows.collect::<Vec<_>>()}))
}
