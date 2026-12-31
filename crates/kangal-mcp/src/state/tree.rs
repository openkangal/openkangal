// SPDX-License-Identifier: AGPL-3.0-or-later
//! The specification tree: one row per feature and the list of bodies.

use super::*;

/// Every body: its features, whether it is in work, which boolean operates
/// it, and the standalone body that shows it (docs/design/features.md §12).
pub(super) fn bodies_json(s: &Session) -> Value {
    let doc = &s.cx.doc;
    doc.bodies()
        .into_iter()
        .map(|b| {
            json!({
                "name": feature_name(s, b),
                "id": b.0,
                "main": doc.main_body() == Some(b),
                "in_work": doc.in_work_body() == Some(b),
                "features": doc.members(b).iter().map(|&f| feature_name(s, f)).collect::<Vec<_>>(),
                "operated_by": doc.operated_by(b).map(|f| feature_name(s, f)),
                "shown_in": feature_name(s, s.cx.build.home(b)),
                "has_solid": s.cx.build.body(b).is_some(),
                "graphics": graphics_json(&doc.state.graphics.of(b)),
            })
        })
        .collect()
}

pub(super) fn tree_json(s: &Session) -> Value {
    let doc = &s.cx.doc;
    if doc.is_drawing() {
        return Value::Array(super::drawing::drawing_rows(s));
    }
    let kind = kangal_core::workspace::DocumentKind::of(doc).key();
    let mut rows = vec![json!({"name": doc.state.name, "kind": kind, "depth": 0})];
    for (id, depth) in doc.tree() {
        let Some(f) = doc.feature(id) else { continue };
        let mut row = json!({
            "id": id.0,
            "name": f.name,
            "kind": kind_name(&f.kind),
            "depth": depth,
            "hidden": f.hidden,
            // Tree operations (features.md §15): what it refers to and what
            // refers to it (Parents/Children).
            "parents": doc.parents(id).iter().map(|&p| feature_name(s, p)).collect::<Vec<_>>(),
            "children": doc.children(id).iter().map(|&c| feature_name(s, c)).collect::<Vec<_>>(),
        });
        if let Some(group) = doc.state.organisation.group_of(id) {
            row["group"] = json!(group.name);
        }
        if f.deactivated {
            row["deactivated"] = json!(true);
        }
        // The rows under a sketch, as the app's tree shows them (CF-01).
        if let FeatureKind::Sketch(sk) = &f.kind {
            row["sketch_rows"] = json!(kangal_core::sketch_tree::rows(sk, s.lang)
                .iter()
                .map(|r| json!({"name": r.name, "depth": depth + r.depth}))
                .collect::<Vec<_>>());
        }
        if s.cx.build.not_applied.contains(&id) {
            // After a mid-body In Work Object: not applied, not failed.
            row["not_applied"] = json!(true);
        }
        if s.cx.build.not_updated.contains(&id) {
            // The update stopped at an earlier failure (CF-34).
            row["not_updated"] = json!(true);
        }
        if doc.in_work_feature() == Some(id) {
            row["in_work"] = json!(true);
        }
        if let Some(text) = s.cx.build.error_text(s.lang, id) {
            if s.cx.build.warned(id) {
                // A warning keeps the result (stale edits, an option left
                // out): not an update error.
                row["update_warning"] = json!(text);
            } else {
                // The faces the error names, with names to pick them by.
                let faces = crate::names::faces_in_text(s, &text);
                if !faces.is_empty() {
                    row["update_error_faces"] = json!(faces);
                }
                row["update_error"] = json!(text);
            }
        }
        // An unsolved sketch (features.md §14): its geometry does not follow
        // its constraints; the conflicting ones by name, as in `sketch`.
        if let (Some(u), FeatureKind::Sketch(sk)) = (s.cx.build.unsolved(id), &f.kind) {
            row["unsolved"] = json!({
                "conflicting": u.constraints.iter().map(|c| match sk.constraint(*c) {
                    Some(k) => k.name(),
                    None => format!("Constraint.{}", c.0),
                }).collect::<Vec<_>>(),
                "elements": u.elements.iter().map(|e| s.pick_name(&Pick::Element(id, *e))).collect::<Vec<_>>(),
            });
        }
        let graphics = graphics_json(&doc.state.graphics.of(id));
        if !graphics.is_null() {
            row["graphics"] = graphics;
        }
        if let Some(remark) = doc.state.remark(id) {
            row["remark"] = json!(remark);
        }
        // The numbers of the feature a formula drives, by path
        // (parameters.md §2).
        let driven: serde_json::Map<String, Value> = kangal_core::params::fields::params(&f.kind)
            .into_iter()
            .filter_map(|p| {
                let target = kangal_core::params::ParamRef::feature(id, p.path);
                doc.formula_of(&target)
                    .map(|formula| (p.shown, json!(formula)))
            })
            .collect();
        if !driven.is_empty() {
            row["formulas"] = Value::Object(driven);
        }
        if !part_design_row(s, f, &mut row)
            && !surface_row(s, f, &mut row)
            && !model_row(s, f, &mut row)
        {
            other_row(s, f, &mut row);
        }
        rows.push(row);
    }
    Value::Array(rows)
}

fn limit_type_key(kind: LimitType) -> &'static str {
    match kind {
        LimitType::Dimension => "dimension",
        LimitType::UpToNext => "up_to_next",
        LimitType::UpToLast => "up_to_last",
        LimitType::UpToPlane => "up_to_plane",
        LimitType::UpToSurface => "up_to_surface",
        LimitType::UpToPoint => "up_to_point",
    }
}

/// A limit of a pad or pocket, for an agent.
pub(super) fn limit_json(s: &Session, limit: &Limit) -> Value {
    let mut v = json!({"type": limit_type_key(limit.kind)});
    match limit.kind {
        LimitType::Dimension => v["length"] = num(limit.length),
        kind => {
            if kind.has_target() {
                v["limit"] = json!(limit.target.map(|t| support_text(s, &t)));
            }
            v["offset"] = num(limit.offset);
        }
    }
    v
}

/// `length 20`, `up_to_plane Plane.1 offset 2`.
pub(super) fn limit_text(s: &Session, limit: &Limit) -> String {
    match limit.kind {
        LimitType::Dimension => format!("length {}", fmt(limit.length)),
        kind => {
            let mut t = limit_type_key(kind).to_owned();
            if let Some(target) = limit.target.filter(|_| kind.has_target()) {
                t += &format!(" {}", support_text(s, &target));
            }
            if limit.offset != 0.0 {
                t += &format!(" offset {}", fmt(limit.offset));
            }
            t
        }
    }
}

/// The reference of a transformation as text: `xy plane`,
/// `Pad.1/Edge(EndCap.1,Side.2)` (the faces the owner made are written
/// without it: it stands in front), `Sketch.2\Line.3`.
/// What the update measured on a freeform result: a Rebuild's deviation
/// (mm), a match's continuity (gap mm, angle degrees, relative
/// deviations of the curvature and of its rate) and whether it is within the connect checker's limits.
pub(super) fn freeform_reading(s: &Session, id: kangal_core::doc::FeatureId, row: &mut Value) {
    let Some(r) = s.cx.build.reading(id) else {
        return;
    };
    if let Some(d) = r.deviation {
        row["deviation"] = num(d);
    }
    if let Some(c) = r.continuity {
        row["continuity"] = json!({
            "gap": num(c.gap.value),
            "angle": num(c.angle.value.to_degrees()),
            "curvature": num(c.curvature.value),
            "curvature_rate": json!(c.rate.map(|r| num(r.value))),
            "within": r.within(),
        });
    }
}
