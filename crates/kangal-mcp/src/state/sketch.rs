// SPDX-License-Identifier: AGPL-3.0-or-later
//! A sketch: its elements, constraints and analysis.

use super::*;
use kangal_core::kernel::spline_shape::{SplineForm, SplineHandle, SplineShape};

pub fn entity_json(curve: &SketchEntity) -> Value {
    match *curve {
        SketchEntity::Line { a, b } => {
            json!({"type": "line", "start": v2(a), "end": v2(b), "length": num(a.distance(b))})
        }
        SketchEntity::Circle { center, radius } => {
            json!({"type": "circle", "center": v2(center), "radius": num(radius)})
        }
        SketchEntity::Arc { center, start, end } => {
            let sweep = kangal_core::kernel::profile::arc_sweep(center, start, end);
            json!({"type": "arc", "center": v2(center), "start": v2(start), "end": v2(end),
                "radius": num(start.distance(center)), "sweep_deg": num(sweep.to_degrees())})
        }
        SketchEntity::Point { p } => json!({"type": "point", "at": v2(p)}),
        SketchEntity::Ellipse {
            center,
            major,
            minor,
            arc,
        } => {
            let mut j = json!({"type": "ellipse", "center": v2(center), "major": v2(major),
                "semi_major": num(major.length()), "semi_minor": num(minor)});
            if let Some([s, e]) = arc {
                j["start"] = v2(s);
                j["end"] = v2(e);
            }
            j
        }
        SketchEntity::Spline {
            ref points,
            closed,
            start_tangent,
            end_tangent,
            ref shape,
        } => {
            let mut j = json!({"type": "spline", "points": points.iter().map(|p| v2(*p)).collect::<Vec<_>>(),
                "closed": closed});
            if let Some(t) = start_tangent {
                j["start_tangent"] = v2(t);
            }
            if let Some(t) = end_tangent {
                j["end_tangent"] = v2(t);
            }
            spline_shape_json(shape, &mut j);
            j
        }
    }
}

/// What the points of a spline are to it, and its handles, when it is not a
/// plain spline through its points.
fn spline_shape_json(shape: &SplineShape, j: &mut Value) {
    match shape.form {
        SplineForm::Through => {}
        SplineForm::Control { degree } => {
            j["form"] = json!("control_points");
            j["degree"] = json!(degree);
            if !shape.weights.is_empty() {
                j["weights"] = shape.weights.iter().map(|w| num(*w)).collect();
            }
        }
        SplineForm::Conic { rho } => {
            j["form"] = json!("conic");
            j["rho"] = num(rho);
        }
    }
    if !shape.handles.is_empty() {
        let row = |h: &SplineHandle| {
            let mut row = json!({"point": h.point, "tip": v2(h.tip)});
            if let Some(k) = h.curvature {
                row["curvature"] = num(k);
            }
            row
        };
        j["handles"] = shape.handles.iter().map(row).collect();
    }
}

pub(super) fn status_name<T: std::fmt::Debug>(status: T) -> String {
    format!("{status:?}").to_lowercase()
}

/// Sketch Analysis: the profiles and problems of the standard elements, in
/// the context of the document like the Sketch Analysis dialog (a Hole's
/// positioning sketch: its point is what it is for, audit T12-i).
fn analysis_json(s: &Session, id: FeatureId, sketch: &Sketch) -> Value {
    let a = kangal_core::sketch_analysis::analyse_in(&s.cx.doc, id)
        .unwrap_or_else(|| kangal_core::sketch_analysis::analyse(sketch));
    let names = |ids: &[kangal_core::sketch::ElementId]| -> Vec<String> {
        ids.iter().map(|id| ref_name(s, Ref::curve(*id))).collect()
    };
    json!({
        "usable": a.usable_for_use(),
        "closed_profiles": a.closed_profiles(),
        "positioning_points": a.positions,
        "open_ends": a.open_ends,
        "profiles": a.profiles.iter().map(|p| json!({
            "closed": p.closed,
            "nested_in": p.depth,
            "elements": names(&p.elements),
            "open_ends": p.open_ends.iter().map(|(r, at)| json!({"end": ref_name(s, *r), "at": v2(*at)})).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
        "problems": a.problems.iter().map(|p| json!({
            "kind": p.kind.id(),
            "label": tr(s.lang, p.kind.key()),
            "elements": names(&p.elements),
            "points": p.points.iter().map(|(r, at)| json!({
                "end": r.map(|r| ref_name(s, r)),
                "at": v2(*at),
            })).collect::<Vec<_>>(),
            "at": v2(p.at),
            "can_close": p.can_close(),
            "repairable_elements": names(&p.targets()),
        })).collect::<Vec<_>>(),
    })
}

pub(super) fn sketch_json(s: &Session, id: FeatureId, sketch: &Sketch) -> Value {
    let solved = s.sketch_solved.as_ref();
    let elements: Vec<Value> = sketch
        .elements
        .iter()
        .map(|e| {
            let mut v = entity_json(&e.curve);
            v["id"] = json!(e.id.0);
            v["name"] = json!(ref_name(s, Ref::curve(e.id)));
            v["role"] = json!(role_name(e.role));
            // An infinite line: no ends, never in a profile.
            if e.infinite {
                v["infinite"] = json!(true);
            }
            if let Some(st) = solved.and_then(|so| so.element(e.id)) {
                v["status"] = json!(status_name(st));
            }
            // Projected / intersected elements (sketch-projection.md).
            if let (Some(link), Some(state)) = (sketch.link(e.id), s.link_state(id, e.id)) {
                v["link"] = json!({
                    "kind": match link.kind {
                        kangal_core::sketch::LinkKind::Projection => "projection",
                        kangal_core::sketch::LinkKind::Intersection => "intersection",
                        kangal_core::sketch::LinkKind::Silhouette => "silhouette",
                    },
                    "source": reference_text(s, &link.source),
                    "broken": state.broken.is_some(),
                    "reason": state.broken.map(|k| tr(s.lang, k)),
                });
            }
            v
        })
        .collect();
    let constraints: Vec<Value> = sketch
        .constraints
        .iter()
        .map(|c| {
            let mut v = json!({
                "id": c.id.0,
                "name": c.name(),
                "kind": constraint_kind_name(&c.kind),
                "refs": c.kind.refs().into_iter().map(|r| ref_name(s, r)).collect::<Vec<_>>(),
            });
            if let Some((value, unit)) = shown_value(&c.kind) {
                v["value"] = num(value);
                v["unit"] = json!(unit);
                v["label"] = c.label_point(sketch).map_or(Value::Null, v2);
            }
            // CF-09: a reference (driven) dimension, a deactivated constraint.
            if c.is_reference() {
                v["reference"] = json!(true);
            }
            if c.deactivated {
                v["deactivated"] = json!(true);
            }
            if let Some(so) = solved {
                if so.conflicting.contains(&c.id) {
                    v["problem"] = json!("conflicting");
                } else if so.redundant.contains(&c.id) {
                    v["problem"] = json!("redundant");
                }
            }
            v
        })
        .collect();
    let plane = s.cx.sketch_plane(id).map_or(
        Value::Null,
        |p| json!({"origin": v3(p.origin), "x": v3(p.x), "y": v3(p.y), "normal": v3(p.normal())}),
    );
    json!({
        "id": id.0,
        "name": feature_name(s, id),
        "support": support_text(s, &sketch.support),
        "plane": plane,
        "new_element_role": role_name(s.cx.element_mode),
        "elements": elements,
        "constraints": constraints,
        "analysis": analysis_json(s, id, sketch),
        "solve": solved.map_or(Value::Null, |so| json!({
            "status": status_name(so.status),
            "degrees_of_freedom": so.dof,
            "redundant": so.redundant.iter().map(|c| c.0).collect::<Vec<_>>(),
            "conflicting": so.conflicting.iter().map(|c| c.0).collect::<Vec<_>>(),
        })),
    })
}
