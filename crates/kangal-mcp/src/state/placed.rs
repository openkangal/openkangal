// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a reply says of places: which way the axes of the sketch go that was
//! opened, and what a hole is measured from (docs/design/mcp.md §4).

use super::*;
use kangal_core::doc::Hole;
use kangal_core::sketch::{Ref, Support};

/// A direction: "+Z" along an axis of the part, else its numbers.
fn way(d: DVec3) -> Value {
    let axes = [("X", DVec3::X), ("Y", DVec3::Y), ("Z", DVec3::Z)];
    for (name, axis) in axes {
        if d.dot(axis).abs() > 1.0 - 1e-12 {
            let sign = if d.dot(axis) > 0.0 { "+" } else { "-" };
            return json!(format!("{sign}{name}"));
        }
    }
    v3(d)
}

/// The axes of the sketch being edited: where its origin lies in the part,
/// and which way H and V go. Null without a sketch.
pub fn sketch_axes(s: &Session) -> Value {
    let plane = s.cx.active_sketch.and_then(|id| s.cx.sketch_plane(id));
    plane.map_or(Value::Null, |p| {
        json!({"h": way(p.x), "v": way(p.y), "normal": way(p.normal()), "origin": v3(p.origin)})
    })
}

/// Where every hole of the part is, and what that is measured from.
pub fn holes(s: &Session) -> Vec<Value> {
    let of = |f: &kangal_core::doc::Feature| match &f.kind {
        FeatureKind::Hole(h) => hole(s, f.id, h),
        _ => None,
    };
    s.cx.doc.state.features.iter().filter_map(of).collect()
}

fn hole(s: &Session, id: FeatureId, hole: &Hole) -> Option<Value> {
    let sketch = s.cx.doc.sketch(hole.sketch)?;
    let plane = s.cx.sketch_plane(hole.sketch)?;
    let (point, at) = sketch.elements.iter().find_map(|e| match e.curve {
        SketchEntity::Point { p } => Some((e.id, p)),
        _ => None,
    })?;
    // What holds the point, by the edges and points of the part it goes to.
    let mut held: Vec<String> = Vec::new();
    for c in &sketch.constraints {
        let refs = c.kind.refs();
        if c.deactivated || !refs.iter().any(|r| r.element() == Some(point)) {
            continue;
        }
        let to = refs.iter().filter(|r| r.element() != Some(point));
        let to: Vec<String> = to.map(|r| target(s, sketch, *r)).collect();
        let mut text = constraint_kind_name(&c.kind).to_owned();
        if !to.is_empty() {
            text += &format!(" to {}", to.join(", "));
        }
        if let Some((v, unit)) = shown_value(&c.kind) {
            text += &format!(" = {} {unit}", fmt(v));
        }
        held.push(text);
    }
    let from = if held.is_empty() {
        let support = support_text(s, &sketch.support);
        let follows = match sketch.support {
            Support::Face(_) => ": it is a point of that face, and the hole moves with it",
            Support::TangentAt { .. } => ": it follows that face, and the hole with it",
            Support::Plane(_) | Support::Frame { .. } => "",
        };
        json!(format!("the origin of the sketch on {support}{follows}"))
    } else {
        json!(held)
    };
    Some(json!({
        "feature": feature_name(s, id),
        "at": v3(plane.point(at, 0.0)),
        "measured_from": from,
        "origin": v3(plane.origin),
        "h": num(at.x),
        "v": num(at.y),
        "h_axis": way(plane.x),
        "v_axis": way(plane.y),
    }))
}

/// What a constraint goes to: the edge or point of the part an element is
/// the projection of, else the element.
fn target(s: &Session, sketch: &kangal_core::sketch::Sketch, r: Ref) -> String {
    let link = r.element().and_then(|e| sketch.link(e));
    link.map_or_else(|| ref_name(s, r), |l| reference_text(s, &l.source))
}
