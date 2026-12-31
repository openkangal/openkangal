// SPDX-License-Identifier: AGPL-3.0-or-later
//! The change summary after a mutating call: a snapshot before and what
//! differs after.

use super::renamed::Named;
use super::*;

// ---- change summary --------------------------------------------------------------

/// Facts about the session, by key, compared before and after a tool call,
/// the numbers of every body's solid, and the names of the features.
pub struct Snapshot(BTreeMap<String, String>, Vec<BodyNumbers>, Named);

/// A body's solid in numbers: its volume (from the exact geometry, as
/// `solids` gives it) and bounding box.
#[derive(Clone)]
struct BodyNumbers {
    body: FeatureId,
    name: String,
    volume: f64,
    exact: bool,
    bbox: Option<(DVec3, DVec3)>,
}

fn constraint_text(s: &Session, kind: &ConstraintKind) -> String {
    let refs: Vec<String> = kind.refs().into_iter().map(|r| ref_name(s, r)).collect();
    let mut t = format!("{} {}", constraint_kind_name(kind), refs.join(", "));
    if let Some((v, unit)) = shown_value(kind) {
        t += &format!(" = {} {unit}", fmt(v));
    }
    t
}

fn element_text(curve: &SketchEntity, role: ElementRole) -> String {
    let g = match *curve {
        SketchEntity::Line { a, b } => format!("line {} to {}", fmt2(a), fmt2(b)),
        SketchEntity::Circle { center, radius } => {
            format!("circle at {} radius {}", fmt2(center), fmt(radius))
        }
        SketchEntity::Arc { center, start, end } => format!(
            "arc at {} from {} to {} radius {}",
            fmt2(center),
            fmt2(start),
            fmt2(end),
            fmt(start.distance(center))
        ),
        SketchEntity::Point { p } => format!("point at {}", fmt2(p)),
        SketchEntity::Ellipse {
            center,
            major,
            minor,
            arc,
        } => format!(
            "{} at {} semi-axes {} and {}, major axis at {} deg",
            if arc.is_some() {
                "elliptic arc"
            } else {
                "ellipse"
            },
            fmt2(center),
            fmt(major.length()),
            fmt(minor),
            fmt(major.y.atan2(major.x).to_degrees())
        ),
        SketchEntity::Spline {
            ref points, closed, ..
        } => format!(
            "{} spline through {}",
            if closed { "closed" } else { "open" },
            points
                .iter()
                .map(|p| fmt2(*p))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    };
    match role {
        ElementRole::Standard => g,
        r => format!("{g} ({})", role_name(r)),
    }
}

impl Snapshot {
    /// What a document that became active (New, Open, Close) is compared
    /// with: a new part under its own name, so the change lists what it has
    /// and the switch is said once, by the caller's "active document" line,
    /// not as a rename of a new part that took no part in it (T11-n).
    pub fn new_part_for(s: &Session) -> Snapshot {
        let mut base = Snapshot::take(&Session::new());
        base.0
            .insert("document".into(), s.cx.doc.state.name.clone());
        // What a new part has and this document has not was not removed: an
        // analysis or a drawing has no planes and no body.
        let has = |name: &str| s.cx.doc.state.features.iter().any(|f| f.name == name);
        base.0
            .retain(|k, _| k.strip_prefix("feature ").is_none_or(has));
        base
    }

    pub fn take(s: &Session) -> Snapshot {
        let mut m = BTreeMap::new();
        let mut put = |k: String, v: String| {
            m.insert(k, v);
        };
        put("workbench".into(), workbench_key(s.cx.workbench).into());
        put(
            "active command".into(),
            s.active_id().unwrap_or("none").into(),
        );
        let sel: Vec<String> = s.cx.selection.iter().map(|i| item_text(s, i)).collect();
        if let Some(id) = s.sticky() {
            put("sticky command".into(), id.into());
        }
        put(
            "selection".into(),
            if sel.is_empty() {
                "nothing".into()
            } else {
                sel.join(", ")
            },
        );
        put("document".into(), s.cx.doc.state.name.clone());
        for f in &s.cx.doc.state.features {
            let mut t = kind_name(&f.kind).to_owned();
            match &f.kind {
                FeatureKind::Pad(p) | FeatureKind::Pocket(p) => {
                    t += &format!(
                        " of {}, {}, second limit {}{}{}",
                        feature_name(s, p.sketch),
                        limit_text(s, &p.first),
                        limit_text(s, &p.second_limit()),
                        if p.reversed { ", reversed" } else { "" },
                        match (p.mirrored, p.ends.whole) {
                            (true, true) => ", mirrored, whole length",
                            (true, false) => ", mirrored",
                            (false, _) => "",
                        }
                    )
                }
                FeatureKind::Shaft(r) | FeatureKind::Groove(r) => {
                    t += &format!(
                        " of {} about {}, angles {} / {} deg{}",
                        feature_name(s, r.sketch),
                        revolution_axis_name(s, r),
                        r.first.to_degrees(),
                        r.second.to_degrees(),
                        if r.reversed { ", reversed" } else { "" }
                    )
                }
                FeatureKind::Hole(h) => {
                    t += &format!(
                        " {:?} diameter {} positioned by {}, {}{}",
                        h.kind,
                        h.diameter,
                        feature_name(s, h.sketch),
                        limit_text(s, &h.limit),
                        if h.reversed { ", reversed" } else { "" }
                    )
                }
                kind if kind.is_transformation() => {
                    let mut row = json!({});
                    transformation_json(s, kind, &mut row);
                    t += &format!(" {row}");
                }
                FeatureKind::Sketch(sk) => t += &format!(" on {}", support_text(s, &sk.support)),
                kind if kind.boolean().is_some() => {
                    if let Some((_, body)) = kind.boolean() {
                        t += &format!(" of {}", feature_name(s, body));
                    }
                }
                FeatureKind::Body if s.cx.doc.in_work_body() == Some(f.id) => t += ", in work",
                FeatureKind::GeometricalSet(_) if s.cx.doc.in_work_container() == Some(f.id) => {
                    t += ", in work"
                }
                kind if kind.is_reference_element() => {
                    if let Some(r) = s.cx.build.resolved(f.id) {
                        t += &format!(" {}", resolved_json(&r));
                    }
                }
                _ => {}
            }
            if f.hidden {
                t += ", hidden";
            }
            // Deactivate / Activate name the feature (audit T12-h).
            if f.deactivated {
                t += ", deactivated";
            }
            if let Some(text) = s.cx.build.error_text(s.lang, f.id) {
                if s.cx.build.warned(f.id) {
                    t += &format!(", update warning: {text}");
                } else {
                    t += &format!(", update error: {text}");
                }
            }
            put(format!("feature {}", f.name), t);
            // The dimensions of a sketch not being edited (the one being
            // edited reports its constraints): a sketch dimension given
            // with set_parameter names the sketch it changed (T12-h).
            if let FeatureKind::Sketch(sk) = &f.kind {
                if s.cx.active_sketch != Some(f.id) {
                    for d in kangal_core::params::fields::dimension_params(sk) {
                        let r = kangal_core::params::ParamRef::feature(f.id, d.path);
                        put(
                            format!("dimension {}", s.cx.doc.param_label(&r)),
                            param_text(s, &r),
                        );
                    }
                }
            }
        }
        // The update order, so that Reorder names what it moved (T12-h).
        put(
            ORDER.into(),
            s.cx.doc
                .state
                .features
                .iter()
                .map(|f| f.name.as_str())
                .collect::<Vec<_>>()
                .join("\n"),
        );
        let materials = &s.cx.doc.state.materials;
        if let Some(m) = &materials.part {
            put("material of the part".into(), m.name.clone());
        }
        for b in &materials.bodies {
            let body = feature_name(s, b.body);
            put(format!("material of {body}"), b.material.name.clone());
        }
        // Parameters and formulas (T10-o): a formula set, removed or
        // re-evaluated shows as a change like a feature does.
        let doc = &s.cx.doc;
        let table = &doc.state.parameters;
        for p in &table.user {
            put(
                format!("parameter {}", p.name),
                s.held_text(&kangal_core::params::ParamRef::User(p.id)),
            );
        }
        if !table.relations.is_empty() {
            let errors = doc.relation_errors();
            for r in &table.relations {
                let mut t = format!(
                    "{} = {}",
                    doc.param_name(&r.target),
                    doc.formula_text(&r.formula)
                );
                if doc.param_value(&r.target).is_some() {
                    t += &format!(" ({})", s.held_text(&r.target));
                }
                if r.deactivated {
                    t += ", deactivated";
                }
                if let Some((_, e)) = errors.iter().find(|(id, _)| *id == r.id) {
                    t += &format!(", error: {}", e.text(s.lang));
                }
                put(format!("formula {}", r.name), t);
            }
        }
        let mut bodies = Vec::new();
        let shapes = &s.cx.build.shapes;
        let measured = kangal_commands::mass::quick_properties_of(shapes);
        for (shape, measured) in shapes.iter().zip(measured) {
            // An empty result has nothing to show: neither a solid of
            // volume 0 nor a line of its own.
            let Some(kind) = shape.solid.kind() else {
                continue;
            };
            // A sheet, wire or points: its own line, no volume.
            if kind != BodyKind::Solid {
                let counts = if kind == BodyKind::Point {
                    format!("{} points", shape.solid.vertices.len())
                } else {
                    format!(
                        "{} faces, {} edges, {} vertices",
                        shape.solid.faces.len(),
                        shape.solid.edges.len(),
                        shape.solid.vertices.len()
                    )
                };
                put(
                    format!(
                        "{} {}",
                        body_kind_name(kind),
                        feature_name(s, shape.feature)
                    ),
                    counts,
                );
                continue;
            }
            let (volume, exact) =
                measured.map_or_else(|| (shape.mesh.volume(), false), |p| (p.volume, p.exact));
            bodies.push(BodyNumbers {
                body: shape.feature,
                name: feature_name(s, shape.feature),
                volume,
                exact,
                bbox: shape.extents(),
            });
            put(
                format!("solid {}", feature_name(s, shape.feature)),
                format!(
                    "volume {}, {} faces, {} edges, {} vertices",
                    fmt(volume),
                    shape.solid.faces.len(),
                    shape.solid.edges.len(),
                    shape.solid.vertices.len()
                ),
            );
        }
        if let Some(sketch) = s.cx.active_sketch.and_then(|id| s.cx.doc.sketch(id)) {
            for e in &sketch.elements {
                put(
                    format!("element {}", ref_name(s, Ref::curve(e.id))),
                    element_text(&e.curve, e.role),
                );
            }
            for c in &sketch.constraints {
                put(
                    format!("constraint {}", c.name()),
                    constraint_text(s, &c.kind),
                );
            }
        }
        // Fix Component frees one that is fixed: a reply says which it was.
        if let Some(p) = s.cx.doc.product() {
            for c in p.components.iter().filter(|c| p.is_fixed(c.id)) {
                put(format!("fix of {}", c.instance), "fixed".into());
            }
        }
        // What is on the sheets, by id: two dimensions may say the same.
        for t in
            s.cx.doc
                .drawing()
                .iter()
                .flat_map(|d| super::drawing::things(d))
        {
            put(
                format!("{} #{}", t.what, t.id),
                format!("{}: {}", t.name, t.about),
            );
        }
        if let Some(so) = &s.sketch_solved {
            put(
                "sketch solve".into(),
                format!("{}, {} degrees of freedom", status_name(so.status), so.dof),
            );
        }
        // The rows of an analysis: a clamp or a force that OK made, what it
        // says of itself, and whether something is missing.
        for (row, about) in super::analysis::rows(s) {
            put(format!("item {row}"), about);
        }
        // A new study is connected to nothing: what it still waits for.
        for (study, inputs) in super::analysis::open_inputs(s) {
            put(format!("open inputs of {study}"), inputs.join(", "));
        }
        if let Some(e) = s.error {
            put("error".into(), tr(s.lang, e).into());
        }
        if let Some(n) = s.notice_text() {
            put("notice".into(), n);
        }
        if let Some((_, text)) = s.question() {
            put("question".into(), text);
        }
        if s.quit {
            put("quit".into(), "requested".into());
        }
        Snapshot(m, bodies, Named::of(s))
    }

    /// The bodies whose solid changed (volume or bounding box), appeared or
    /// went: `[{body, features, before, after, delta, bbox_before,
    /// bbox_after, volume_approximate}]` (docs/design/mcp.md §4, "Volume
    /// changes"). `features` are the features of the body that the call
    /// added or changed.
    pub fn volume_changes(&self, s: &Session, after: &Snapshot) -> Vec<Value> {
        let same_volume = |a: f64, b: f64| (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0);
        let same_box = |a: Option<(DVec3, DVec3)>, b: Option<(DVec3, DVec3)>| match (a, b) {
            (Some(a), Some(b)) => a.0.distance(b.0) < 1e-9 && a.1.distance(b.1) < 1e-9,
            (None, None) => true,
            _ => false,
        };
        // The features this call added or changed.
        let touched: Vec<FeatureId> = after
            .0
            .iter()
            .filter(|(k, v)| k.starts_with("feature ") && self.0.get(*k) != Some(*v))
            .filter_map(|(k, _)| {
                let name = &k["feature ".len()..];
                s.cx.doc.state.features.iter().find(|f| f.name == name)
            })
            .map(|f| f.id)
            .collect();
        let mut out = Vec::new();
        let mut bodies: Vec<FeatureId> = self.1.iter().map(|b| b.body).collect();
        for b in &after.1 {
            if !bodies.contains(&b.body) {
                bodies.push(b.body);
            }
        }
        for body in bodies {
            let old = self.1.iter().find(|b| b.body == body);
            let new = after.1.iter().find(|b| b.body == body);
            if let (Some(o), Some(n)) = (old, new) {
                if same_volume(o.volume, n.volume) && same_box(o.bbox, n.bbox) {
                    continue;
                }
            }
            let volume = |b: Option<&BodyNumbers>| b.map(|b| num(b.volume));
            let features: Vec<String> = touched
                .iter()
                .filter(|&&f| f != body && s.cx.build.home(f) == body)
                .map(|&f| feature_name(s, f))
                .collect();
            let either = new.or(old).expect("a body before or after");
            out.push(json!({
                "body": either.name,
                "features": features,
                "before": volume(old),
                "after": volume(new),
                "delta": num(new.map_or(0.0, |b| b.volume) - old.map_or(0.0, |b| b.volume)),
                "bbox_before": bbox(old.and_then(|b| b.bbox)),
                "bbox_after": bbox(new.and_then(|b| b.bbox)),
                "volume_approximate": !(old.is_none_or(|b| b.exact) && new.is_none_or(|b| b.exact)),
            }));
        }
        out
    }

    /// One line per fact that appeared, disappeared or changed, and one per
    /// feature with a new name.
    pub fn changes(&self, after: &Snapshot) -> Vec<String> {
        let renamed = self.2.renamed(&after.2);
        let mut out: Vec<String> = renamed.lines().collect();
        let before = renamed.facts(&self.0);
        // Sketch details are only captured while a sketch is being edited, so
        // entering or leaving the Sketcher reports the workbench change only.
        let switched = before.get("workbench") != after.0.get("workbench");
        let detail = |k: &str| {
            switched
                && (k.starts_with("element ")
                    || k.starts_with("constraint ")
                    || k.starts_with("dimension ")
                    || k == "sketch solve")
        };
        for (k, old) in &before {
            if detail(k) {
                continue;
            }
            if k == ORDER {
                if let Some(new) = after.0.get(k) {
                    let selected = after.0.get("selection").map_or("", String::as_str);
                    out.extend(moved(old, new, selected));
                }
                continue;
            }
            match after.0.get(k) {
                None => out.push(format!("removed {k} ({old})")),
                Some(new) if new != old => out.push(format!("{k}: {old} -> {new}")),
                _ => {}
            }
        }
        for (k, new) in &after.0 {
            if !before.contains_key(k) && !detail(k) {
                out.push(format!("added {k}: {new}"));
            }
        }
        out
    }
}

/// The snapshot key of the update order: feature names, one per line.
const ORDER: &str = "order";

/// The features whose place in the update order changed (Reorder, audit
/// T12-h): those of `old` and `new` outside their longest common
/// subsequence, each with the feature it now follows. Of equally long
/// subsequences the one that leaves the `selected` features out wins
/// (Reorder selects what it moved: two neighbours that swap places could
/// be either one moving). Added and removed features are left to their own
/// lines; `old` has the names of now.
fn moved(old: &str, new: &str, selected: &str) -> Vec<String> {
    let old: Vec<&str> = old.split('\n').filter(|n| !n.is_empty()).collect();
    let new: Vec<&str> = new.split('\n').filter(|n| !n.is_empty()).collect();
    let a: Vec<&str> = old.iter().copied().filter(|n| new.contains(n)).collect();
    let b: Vec<&str> = new.iter().copied().filter(|n| old.contains(n)).collect();
    if a == b {
        return Vec::new();
    }
    // Longest common subsequence of the shared names, a selected name
    // weighing a little less.
    let selected: Vec<&str> = selected.split(", ").collect();
    let (n, m) = (a.len(), b.len());
    let weight = |name: &str| 2 * n - usize::from(selected.contains(&name));
    let mut len = vec![vec![0usize; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            len[i][j] = if a[i] == b[j] {
                (len[i + 1][j + 1] + weight(a[i])).max(len[i + 1][j].max(len[i][j + 1]))
            } else {
                len[i + 1][j].max(len[i][j + 1])
            };
        }
    }
    let mut kept = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if a[i] == b[j] && len[i][j] == len[i + 1][j + 1] + weight(a[i]) {
            kept.push(a[i]);
            i += 1;
            j += 1;
        } else if len[i + 1][j] >= len[i][j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    let after = |list: &[&str], name: &str| {
        let at = list.iter().position(|n| *n == name).unwrap_or(0);
        match at {
            0 => "first".to_owned(),
            k => format!("after {}", list[k - 1]),
        }
    };
    // Features that moved together (a feature with its sketch) make one
    // line: neighbours in the new order, all moved.
    let mut runs: Vec<Vec<&str>> = Vec::new();
    let mut previous: Option<&str> = None;
    for name in new.iter().copied() {
        if kept.contains(&name) || !b.contains(&name) {
            previous = None;
            continue;
        }
        match (previous, runs.last_mut()) {
            (Some(_), Some(run)) => run.push(name),
            _ => runs.push(vec![name]),
        }
        previous = Some(name);
    }
    runs.iter()
        .map(|run| {
            format!(
                "moved feature{} {}: {} -> {}",
                if run.len() > 1 { "s" } else { "" },
                run.join(", "),
                after(&old, run[0]),
                after(&new, run[0])
            )
        })
        .collect()
}

/// The axis of a Shaft or Groove as the tree and the dialog name it: a
/// reference line, an axis of an axis system or of the part origin (`Z
/// Axis`), an edge or face of the body, else the line of the profile sketch
/// (T10-p).
pub(super) fn revolution_axis_name(s: &Session, r: &kangal_core::doc::Revolution) -> String {
    match (r.axis_line, r.axis_frame, &r.axis_ref) {
        (Some(line), _, _) => feature_name(s, line),
        (None, Some(frame), _) => s.frame_name(&frame),
        (None, None, Some(axis)) => {
            let pick = kangal_core::transformation::pick_of(&s.cx, axis);
            s.pick_name(&pick)
        }
        (None, None, None) => s.pick_name(&Pick::Element(r.sketch, r.axis)),
    }
}

/// A parameter's value with its unit, with ` (formula ...)` when a formula
/// drives it.
pub fn param_text(s: &Session, target: &kangal_core::params::ParamRef) -> String {
    let doc = &s.cx.doc;
    if doc.param_value(target).is_none() {
        return "gone".to_owned();
    }
    if let Some(why) = doc.not_known(target) {
        return why.text(s.lang);
    }
    let mut t = s.held_text(target);
    if let Some(f) = doc.formula_of(target) {
        t += &format!(" (formula {f})");
    }
    t
}

/// The summary returned after a mutating tool call.
pub fn summary_json(s: &Session, before: &Snapshot, notes: &[String]) -> Value {
    let after = Snapshot::take(s);
    let mut v = json!({
        "changes": before.changes(&after),
        "prompt": s.prompt(),
        "workbench": workbench_key(s.cx.workbench),
        "active_command": s.active_id(),
        "sticky_command": s.sticky(),
    });
    if let Some(tab) = s.ribbon_tab() {
        v["ribbon_tab"] = json!(tab);
    }
    if let Some(id) = s.parked_id() {
        v["parked_command"] = json!(id);
    }
    if !s.live_fields().is_empty() {
        v["value_fields"] = value_fields_json(s);
    }
    let dialog = dialog_json(s);
    if !dialog.is_null() {
        v["dialog"] = dialog;
    }
    let settings = tool_settings_json(s);
    if !settings.is_null() {
        v["tool_settings"] = settings;
    }
    if let Some(e) = s.error {
        v["error"] = json!(tr(s.lang, e));
    }
    if let Some(n) = s.notice_text() {
        v["notice"] = json!(n);
    }
    // What the status bar says in words: why a command was refused, what it
    // left out.
    if let Some(t) = &s.status_text {
        v["status_text"] = json!(t);
    }
    if let Some((_, text)) = s.question() {
        let who = match s.asks_the_person() {
            true => "The person at the window answers it.".to_owned(),
            false => {
                let names: Vec<&str> = s.answers().iter().map(|a| a.0.name()).collect();
                format!("Reply with the answer tool ({}).", names.join(" / "))
            }
        };
        v["question"] = json!(format!("{text} {who}"));
    }
    if !notes.is_empty() {
        v["notes"] = json!(notes);
    }
    let volumes = before.volume_changes(s, &after);
    if !volumes.is_empty() {
        v["volumes"] = json!(volumes);
    }
    v
}

/// The position of a sketch point of the sketch being edited.
pub fn point_of(sketch: &Sketch, r: Ref) -> Option<DVec2> {
    r.element()?;
    sketch.point(&r)
}
