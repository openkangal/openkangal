// SPDX-License-Identifier: AGPL-3.0-or-later
//! Reading the arguments of a tool call.

use super::*;

// ---- arguments -------------------------------------------------------------------

pub(crate) type Args = Map<String, Value>;

pub(super) fn number(args: &Args, key: &str) -> Result<f64, String> {
    args.get(key)
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite())
        .ok_or_else(|| format!("'{key}' must be a number"))
}

pub(super) fn opt_number(args: &Args, key: &str, default: f64) -> Result<f64, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(_) => number(args, key),
    }
}

pub(super) fn string<'a>(args: &'a Args, key: &str) -> Result<&'a str, String> {
    args.get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("'{key}' must be a string"))
}

/// A point argument (audit F-09): the canonical shape is an array, `[x, y]`
/// in the sketch plane or `[x, y, z]` in the model (mm), as every output
/// writes points; an object `{x, y}` / `{x, y, z}` is accepted too.
fn point_value(v: &Value, n: usize) -> Option<Vec<f64>> {
    let p: Vec<f64> = match v {
        Value::Array(a) => a.iter().map(Value::as_f64).collect::<Option<_>>()?,
        Value::Object(o) => ["x", "y", "z"][..n]
            .iter()
            .map(|k| o.get(*k).and_then(Value::as_f64))
            .collect::<Option<_>>()?,
        _ => return None,
    };
    (p.len() == n && p.iter().all(|c| c.is_finite())).then_some(p)
}

/// The point `key` of the sketch plane: `[x, y]` (or `{x, y}`).
pub(super) fn point2_arg(args: &Args, key: &str) -> Result<DVec2, String> {
    args.get(key)
        .and_then(|v| point_value(v, 2))
        .map(|p| DVec2::new(p[0], p[1]))
        .ok_or_else(|| format!("'{key}' must be a point [x, y] in mm"))
}

/// A sketch point given as `key` (`[x, y]`, canonical) or as the numbers
/// `x` and `y` (the older form, kept).
pub(super) fn xy_arg(args: &Args, key: &str) -> Result<DVec2, String> {
    if args.get(key).is_some_and(|v| !v.is_null()) {
        point2_arg(args, key)
    } else {
        Ok(DVec2::new(number(args, "x")?, number(args, "y")?))
    }
}

/// The optional `at` argument: a model point `[x, y, z]` (mm; `{x, y, z}`
/// is accepted too).
pub(super) fn point_at(args: &Args) -> Result<Option<kangal_core::DVec3>, String> {
    let Some(v) = args.get("at").filter(|v| !v.is_null()) else {
        return Ok(None);
    };
    match point_value(v, 3) {
        Some(p) => Ok(Some(kangal_core::DVec3::new(p[0], p[1], p[2]))),
        None => Err("'at' must be [x, y, z] in mm".into()),
    }
}

/// A parameter by its name or path (`H`, `Pad.1\FirstLimit\Length`).
pub(super) fn parameter(s: &Session, name: &str) -> Result<kangal_core::params::ParamRef, String> {
    s.resolve_param(name).ok_or_else(|| {
        format!("no parameter is called '{name}' (list_parameters lists names and paths)")
    })
}

pub(crate) fn opt_string<'a>(args: &'a Args, key: &str) -> Result<Option<&'a str>, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(_) => string(args, key).map(Some),
    }
}

pub(crate) fn flag(args: &Args, key: &str) -> Result<bool, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(false),
        Some(v) => v
            .as_bool()
            .ok_or_else(|| format!("'{key}' must be true or false")),
    }
}

pub(super) fn integer(args: &Args, key: &str) -> Result<u64, String> {
    args.get(key)
        .and_then(Value::as_u64)
        .ok_or_else(|| format!("'{key}' must be a non-negative integer"))
}

pub(super) fn id32(args: &Args, key: &str) -> Result<u32, String> {
    u32::try_from(integer(args, key)?).map_err(|_| format!("'{key}' is too large"))
}

/// An id written as text: `12`, or `#12` as an answer writes what has no
/// name.
pub(super) fn id_text(text: &str) -> Option<u64> {
    let text = text.trim();
    text.strip_prefix('#').unwrap_or(text).parse().ok()
}

/// A solid of a component by its own name (`Pump.1\Flange.2`: a part of a
/// sub-product, or one body of several) or by the id it is shown under.
fn solid_of_component(s: &Session, value: Option<&Value>) -> Option<FeatureId> {
    let id = match value? {
        Value::Number(n) => n.as_u64(),
        Value::String(text) => id_text(text),
        _ => None,
    };
    let solids = s.solids_of_others();
    let text = value.and_then(Value::as_str);
    let found = (solids.iter()).find(|(f, name)| Some(f.0) == id || text == Some(name));
    found.map(|(f, _)| *f)
}

/// A feature by name or id.
pub(super) fn feature(s: &Session, value: Option<&Value>) -> Result<FeatureId, String> {
    // In a product: a component, by its id or instance name (what the
    // view shows of it; docs/design/assembly.md).
    if let Some(p) = s.cx.doc.product() {
        // An assembly constraint, by its name or id (list_constraints).
        let constraint = match value {
            Some(Value::Number(n)) => n.as_u64().and_then(|id| p.constraint(id)),
            Some(Value::String(name)) => p
                .constraints
                .iter()
                .find(|k| k.name == *name)
                .or_else(|| id_text(name).and_then(|id| p.constraint(id))),
            _ => None,
        };
        if let Some(k) = constraint {
            return Ok(kangal_core::product::constraint_item(k.id));
        }
        // A mechanism or a joint, by its name or id.
        let kinematic = p.mechanisms.iter().find_map(|m| {
            let names =
                std::iter::once((m.id, &m.name)).chain(m.joints.iter().map(|j| (j.id, &j.name)));
            let mut names = names;
            names
                .find(|(id, n)| match value {
                    Some(Value::Number(v)) => v.as_u64() == Some(*id),
                    Some(Value::String(v)) => v == *n,
                    _ => false,
                })
                .map(|(id, _)| id)
        });
        // A hole drilled in the product, the same way.
        let drilled = p.cuts.iter().find(|c| match value {
            Some(Value::Number(v)) => v.as_u64() == Some(c.id),
            Some(Value::String(v)) => *v == c.name,
            _ => false,
        });
        let welded = p.welds.iter().find(|w| match value {
            Some(Value::Number(v)) => v.as_u64() == Some(w.id),
            Some(Value::String(v)) => *v == w.name,
            _ => false,
        });
        let drilled = drilled.map(|c| c.id).or(welded.map(|w| w.id));
        // A row or a mirrored pair, by its name or id.
        let follows = p.features.iter().find(|f| match value {
            Some(Value::Number(v)) => v.as_u64() == Some(f.id()),
            Some(Value::String(v)) => v == f.name(),
            _ => false,
        });
        if let Some(id) = kinematic.or(drilled).or(follows.map(|f| f.id())) {
            return Ok(kangal_core::product::constraint_item(id));
        }
        // The product itself, by its name: the tree's top row (the target
        // New Part and the others wait for).
        if matches!(value, Some(Value::String(name)) if *name == s.cx.doc.state.name) {
            return Ok(kangal_core::product::root_item());
        }
        let found = match value {
            Some(Value::Number(n)) => n.as_u64().and_then(|id| p.component(id)),
            Some(Value::String(name)) => p
                .all()
                .into_iter()
                .find(|c| c.instance == *name)
                .or_else(|| id_text(name).and_then(|id| p.component(id))),
            _ => None,
        };
        return match found {
            Some(c) => Ok(kangal_core::product::view_id(c.id, 0)),
            None => solid_of_component(s, value).ok_or_else(|| {
                "no component with this id or instance name; list_components gives them".into()
            }),
        };
    }
    if s.is_analysis() {
        return super::arguments_analysis::analysed(s, value);
    }
    if s.is_drawing() {
        return super::arguments_drawing::item(s, value);
    }
    let features = &s.cx.doc.state.features;
    let by_id = |id: u64| {
        features
            .iter()
            .find(|f| f.id.0 == id)
            .map(|f| f.id)
            .ok_or_else(|| format!("no feature with id {id}"))
    };
    match value {
        Some(Value::Number(n)) => by_id(n.as_u64().ok_or("'feature' id must be an integer")?),
        Some(Value::String(name)) => {
            if let Some(f) = features.iter().find(|f| f.name == *name) {
                return Ok(f.id);
            }
            if let Some(f) = features.iter().find(|f| f.name.eq_ignore_ascii_case(name)) {
                return Ok(f.id);
            }
            match id_text(name) {
                Some(id) => by_id(id),
                None => {
                    let names: Vec<&str> = features.iter().map(|f| f.name.as_str()).collect();
                    Err(format!(
                        "no feature named '{name}'; features: {}",
                        names.join(", ")
                    ))
                }
            }
        }
        _ => Err("'feature' must be a feature name or id".into()),
    }
}

pub(super) fn active_sketch(s: &Session) -> Result<FeatureId, String> {
    s.cx.active_sketch
        .ok_or_else(|| "not in the Sketcher: create a sketch or activate one first".into())
}

pub(super) fn element(s: &Session, id: u32) -> Result<ElementId, String> {
    let sketch = active_sketch(s)?;
    let id = ElementId(id);
    match s.cx.doc.sketch(sketch).and_then(|sk| sk.element(id)) {
        Some(_) => Ok(id),
        None => Err(format!("the sketch being edited has no element {}", id.0)),
    }
}

pub(super) fn constraint(s: &Session, id: u32) -> Result<ConstraintId, String> {
    let sketch = active_sketch(s)?;
    let id = ConstraintId(id);
    match s.cx.doc.sketch(sketch).and_then(|sk| sk.constraint(id)) {
        Some(_) => Ok(id),
        None => Err(format!(
            "the sketch being edited has no constraint {}",
            id.0
        )),
    }
}

pub(super) fn element_part(
    s: &Session,
    element_arg: Option<&Value>,
    part: &str,
) -> Result<Ref, String> {
    let id = || -> Result<ElementId, String> {
        let raw = element_arg
            .and_then(Value::as_u64)
            .ok_or_else(|| format!("part '{part}' needs 'element' (an element id)"))?;
        element(s, u32::try_from(raw).map_err(|_| "element id too large")?)
    };
    Ok(match part {
        "start" => Ref::start(id()?),
        "end" => Ref::end(id()?),
        "center" | "centre" => Ref::center(id()?),
        "origin" => Ref::ORIGIN,
        "h_axis" => Ref::H_AXIS,
        "v_axis" => Ref::V_AXIS,
        // A spline's interpolation point other than its first and last.
        p if p.starts_with("point_") => {
            let k = p["point_".len()..]
                .parse::<u32>()
                .map_err(|_| format!("unknown part '{part}'"))?;
            Ref {
                geom: kangal_core::sketch::Geom::Element(id()?),
                part: Part::Through(k),
            }
        }
        // The tip of a spline's handle at a point.
        p if p.starts_with("handle_") => {
            let k = p["handle_".len()..]
                .parse::<u32>()
                .map_err(|_| format!("unknown part '{part}'"))?;
            Ref {
                geom: kangal_core::sketch::Geom::Element(id()?),
                part: Part::Handle(k),
            }
        }
        _ => return Err(format!("unknown part '{part}'")),
    })
}

pub(super) fn sub_ref(kind: &str, index: usize) -> Result<SubRef, String> {
    match kind {
        "face" => Ok(SubRef::Face(index)),
        "edge" => Ok(SubRef::Edge(index)),
        "vertex" => Ok(SubRef::Vertex(index)),
        _ => Err(format!("unknown kind '{kind}' (face, edge or vertex)")),
    }
}

/// Checks that `sub` exists in the solid of `feature`.
pub(super) fn checked_sub(s: &Session, feature: FeatureId, sub: SubRef) -> Result<SubRef, String> {
    let shape =
        s.cx.build
            .shape(feature)
            .ok_or_else(|| format!("{} has no solid", state::feature_name(s, feature)))?;
    let (count, kind) = match sub {
        SubRef::Face(i) => (shape.solid.faces.len(), i),
        SubRef::Edge(i) => (shape.solid.edges.len(), i),
        SubRef::Vertex(i) => (shape.solid.vertices.len(), i),
    };
    if kind >= count {
        return Err(format!("index {kind} out of range (the solid has {count})"));
    }
    Ok(sub)
}

pub(super) fn selection_item(s: &Session, v: &Value) -> Result<SelItem, String> {
    let obj = v
        .as_object()
        .ok_or("every item must be an object; see the tool schema")?;
    if let Some(name) = opt_string(obj, "name")? {
        let given = match obj.get("feature") {
            None | Some(Value::Null) => None,
            v => Some(feature(s, v)?),
        };
        let (f, sub) = crate::names::find_sub(s, given, name)?;
        return s.sub_item(f, sub).ok_or_else(|| "no solid".into());
    }
    if obj.contains_key("feature") {
        let f = feature(s, obj.get("feature"))?;
        for kind in ["face", "edge", "vertex"] {
            if obj.contains_key(kind) {
                let index = integer(obj, kind)? as usize;
                let sub = checked_sub(s, f, sub_ref(kind, index)?)?;
                return s.sub_item(f, sub).ok_or_else(|| "no solid".into());
            }
        }
        return Ok(SelItem::Feature(f));
    }
    if obj.contains_key("constraint") {
        let sketch = active_sketch(s)?;
        let id = constraint(s, id32(obj, "constraint")?)?;
        return Ok(SelItem::Constraint { sketch, id });
    }
    if obj.contains_key("element") {
        let sketch = active_sketch(s)?;
        return Ok(match opt_string(obj, "part")? {
            Some(part) => SelItem::Point {
                sketch,
                at: element_part(s, obj.get("element"), part)?,
            },
            None => SelItem::Element {
                sketch,
                id: element(s, id32(obj, "element")?)?,
            },
        });
    }
    Err("an item needs 'feature', 'name', 'element' or 'constraint'".into())
}
