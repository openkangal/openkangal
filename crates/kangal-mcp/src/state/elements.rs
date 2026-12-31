// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rows of the reference elements, transformations and patterns.

use super::*;

/// A reference element's definition: its type, references and values.
pub(super) fn element_json(s: &Session, kind: &FeatureKind, row: &mut Value) {
    use kangal_core::reference::{LineDef, PlaneDef, PointDef};
    let r = |x: &Reference| json!(reference_text(s, x));
    let o = |x: &Option<Reference>| json!(x.as_ref().map(|x| reference_text(s, x)));
    let fields = match kind {
        FeatureKind::RefPoint(d) => match d {
            PointDef::Coordinates { x, y, z, reference } => json!({
                "type": "coordinates", "x": num(*x), "y": num(*y), "z": num(*z),
                "reference": o(reference),
            }),
            PointDef::OnCurve {
                curve,
                measure,
                distance,
                ratio,
                reversed,
            } => json!({
                "type": "on_curve", "curve": r(curve), "measure": format!("{measure:?}"),
                "distance": num(*distance), "ratio": num(*ratio), "reversed": reversed,
            }),
            PointDef::OnPlane {
                plane,
                h,
                v,
                reference,
            } => json!({
                "type": "on_plane", "plane": r(plane), "h": num(*h), "v": num(*v),
                "reference": o(reference),
            }),
            PointDef::Center { element } => json!({ "type": "center", "element": r(element) }),
            PointDef::Middle { face, whole } => json!({
                "type": if *whole { "centre_of_mass" } else { "centre_of_area" }, "face": r(face),
            }),
            PointDef::Nearest { first, second } => json!({
                "type": "nearest", "first": r(first), "second": r(second),
            }),
            PointDef::Between {
                first,
                second,
                ratio,
                reversed,
            } => json!({
                "type": "between", "first": r(first), "second": r(second),
                "ratio": num(*ratio), "reversed": reversed,
            }),
            PointDef::TangentOnCurve {
                curve,
                direction,
                other,
            } => json!({
                "type": "tangent_on_curve", "curve": r(curve), "direction": r(direction),
                "second_solution": other,
            }),
            PointDef::OnSurface {
                surface,
                direction,
                distance,
                reference,
                across,
            } => json!({
                "type": "on_surface", "surface": r(surface), "direction": o(direction),
                "distance": num(*distance), "reference": o(reference),
                "across": across.map(num),
            }),
            PointDef::Explicit { at, link } => json!({
                "type": "explicit", "at": arr(at), "link": link_json(link),
            }),
        },
        FeatureKind::RefLine(d) => match d {
            LineDef::PointPoint {
                first,
                second,
                start,
                end,
                ..
            } => json!({
                "type": "point_point", "first": r(first), "second": r(second),
                "start": num(*start), "end": num(*end),
            }),
            LineDef::PointDirection {
                point,
                direction,
                start,
                end,
                reversed,
                ..
            } => json!({
                "type": "point_direction", "point": r(point), "direction": r(direction),
                "start": num(*start), "end": num(*end), "reversed": reversed,
            }),
            LineDef::Normal {
                point,
                surface,
                start,
                end,
                reversed,
                ..
            } => json!({
                "type": "normal", "point": r(point), "surface": r(surface),
                "start": num(*start), "end": num(*end), "reversed": reversed,
            }),
            LineDef::AngleToCurve {
                curve,
                support,
                point,
                angle,
                start,
                end,
                reversed,
                ..
            } => json!({
                "type": "angle_to_curve", "curve": r(curve), "support": o(support),
                "point": r(point), "angle": num(angle.to_degrees()),
                "start": num(*start), "end": num(*end), "reversed": reversed,
            }),
            LineDef::TangentToCurve {
                curve,
                point,
                start,
                end,
                reversed,
                ..
            } => json!({
                "type": "tangent_to_curve", "curve": r(curve), "point": r(point),
                "start": num(*start), "end": num(*end), "reversed": reversed,
            }),
            LineDef::Bitangent {
                first,
                second,
                solution,
                start,
                end,
                ..
            } => json!({
                "type": "bitangent", "first": r(first), "second": r(second),
                "solution": solution, "start": num(*start), "end": num(*end),
            }),
            LineDef::Bisecting {
                first,
                second,
                point,
                other,
                start,
                end,
                reversed,
                ..
            } => json!({
                "type": "bisecting", "first": r(first), "second": r(second), "point": o(point),
                "solution": if *other { 2 } else { 1 },
                "start": num(*start), "end": num(*end), "reversed": reversed,
            }),
            LineDef::Explicit { start, end, link } => json!({
                "type": "explicit", "start": arr(start), "end": arr(end),
                "link": link_json(link),
            }),
        },
        FeatureKind::RefPlane(d) => match d {
            PlaneDef::Offset {
                plane,
                offset,
                reversed,
            } => json!({
                "type": "offset", "plane": r(plane), "offset": num(*offset), "reversed": reversed,
            }),
            PlaneDef::ParallelThroughPoint { plane, point } => json!({
                "type": "parallel_through_point", "plane": r(plane), "point": r(point),
            }),
            PlaneDef::Angle { axis, plane, angle } => json!({
                "type": "angle", "axis": r(axis), "plane": r(plane),
                "angle": num(angle.to_degrees()),
            }),
            PlaneDef::ThreePoints {
                first,
                second,
                third,
            } => json!({
                "type": "three_points", "first": r(first), "second": r(second), "third": r(third),
            }),
            PlaneDef::TwoLines { first, second } => json!({
                "type": "two_lines", "first": r(first), "second": r(second),
            }),
            PlaneDef::PointLine { point, line } => json!({
                "type": "point_line", "point": r(point), "line": r(line),
            }),
            PlaneDef::Tangent { surface, point } => json!({
                "type": "tangent", "surface": r(surface), "point": r(point),
            }),
            PlaneDef::NormalToCurve { curve, point } => json!({
                "type": "normal_to_curve", "curve": r(curve), "point": o(point),
            }),
            PlaneDef::Equation { a, b, c, d, point } => json!({
                "type": "equation", "a": num(*a), "b": num(*b), "c": num(*c), "d": num(*d),
                "point": o(point),
            }),
            PlaneDef::ThroughCurve { curve } => json!({
                "type": "through_planar_curve", "curve": r(curve),
            }),
            PlaneDef::Between {
                first,
                second,
                ratio,
            } => json!({
                "type": "between", "first": r(first), "second": r(second), "ratio": num(*ratio),
            }),
            PlaneDef::MeanThroughPoints { points } => json!({
                "type": "mean_through_points",
                "points": points.iter().map(|x| reference_text(s, x)).collect::<Vec<_>>(),
            }),
            PlaneDef::Explicit { origin, x, y, link } => json!({
                "type": "explicit", "origin": arr(origin), "x": arr(x), "y": arr(y),
                "link": link_json(link),
            }),
        },
        FeatureKind::AxisSystem(kangal_core::reference::AxisSystemDef::Standard {
            origin,
            x,
            y,
            z,
            reversed,
        }) => json!({
            "type": "standard", "origin": o(origin), "x_axis": o(x), "y_axis": o(y),
            "z_axis": o(z), "reversed": reversed,
            // Its parts, for click_frame (features.md §18).
            "parts": kangal_core::reference::FramePart::ALL.iter().map(|p| p.code()).collect::<Vec<_>>(),
        }),
        FeatureKind::AxisSystem(kangal_core::reference::AxisSystemDef::Euler {
            origin,
            at,
            angles,
        }) => json!({
            "type": "euler", "origin": o(origin), "at": arr(at),
            "angles_deg": arr(&angles.map(f64::to_degrees)),
            "parts": kangal_core::reference::FramePart::ALL.iter().map(|p| p.code()).collect::<Vec<_>>(),
        }),
        _ => return,
    };
    let mut fields = fields;
    // A line's length type and mirrored extent.
    if let (FeatureKind::RefLine(d), Value::Object(f)) = (kind, &mut fields) {
        use kangal_core::reference::LineLength;
        let (length, mirrored) = d.extent();
        let length = match length {
            LineLength::Length => "length",
            LineLength::Infinite => "infinite",
            LineLength::InfiniteStart => "infinite_start",
            LineLength::InfiniteEnd => "infinite_end",
        };
        f.insert("length".into(), json!(length));
        f.insert("mirrored".into(), json!(mirrored));
    }
    if let (Some(row), Value::Object(fields)) = (row.as_object_mut(), fields) {
        row.extend(fields);
    }
}

pub(super) fn reference_text(s: &Session, r: &Reference) -> String {
    match r {
        Reference::Plane(id) => feature_name(s, *id),
        Reference::Sub(name) => {
            let owner = r.features().last().copied().unwrap_or(FeatureId(0));
            format!(
                "{}/{}",
                feature_name(s, owner),
                sub_text_short(s, owner, name)
            )
        }
        Reference::Element { sketch, element } => s.pick_name(&Pick::Element(*sketch, *element)),
        Reference::Frame(frame) => s.frame_name(frame),
    }
}

/// The data of a Translation, Rotation or Symmetry, for an agent.
pub(super) fn transformation_json(s: &Session, kind: &FeatureKind, row: &mut Value) {
    match kind {
        FeatureKind::Translation(t) => match t.mode {
            TranslationMode::Direction => {
                row["mode"] = json!("direction");
                row["direction"] = json!(t.direction.as_ref().map(|r| reference_text(s, r)));
                row["distance"] = num(t.distance);
            }
            TranslationMode::Coordinates => {
                row["mode"] = json!("coordinates");
                row["vector"] = json!([num(t.vector.x), num(t.vector.y), num(t.vector.z)]);
            }
            TranslationMode::PointToPoint => {
                row["mode"] = json!("point_to_point");
                row["points"] = json!(t
                    .points
                    .iter()
                    .map(|r| reference_text(s, r))
                    .collect::<Vec<_>>());
            }
        },
        FeatureKind::Rotation(r) => {
            row["mode"] = json!(match r.mode {
                kangal_core::doc::RotationMode::AxisAngle => "axis_angle",
                kangal_core::doc::RotationMode::AxisTwoElements => "axis_two_elements",
                kangal_core::doc::RotationMode::ThreePoints => "three_points",
            });
            row["axis"] = json!(r.axis.as_ref().map(|a| reference_text(s, a)));
            row["angle"] = num(r.angle.to_degrees());
            if !r.elements.is_empty() {
                row["elements"] = json!(r
                    .elements
                    .iter()
                    .map(|e| reference_text(s, e))
                    .collect::<Vec<_>>());
            }
        }
        FeatureKind::Symmetry(m) => row["reference"] = json!(reference_text(s, &m.reference)),
        FeatureKind::Scaling(m) => {
            row["reference"] = json!(reference_text(s, &m.reference));
            row["ratio"] = num(m.ratio);
        }
        FeatureKind::AxisToAxis(m) => {
            row["reference"] = json!(reference_text(s, &m.reference));
            row["target"] = json!(reference_text(s, &m.target));
        }
        FeatureKind::Affinity(m) => {
            row["origin"] = json!(m.origin.as_ref().map(|r| reference_text(s, r)));
            row["plane"] = json!(m.plane.as_ref().map(|r| reference_text(s, r)));
            row["axis"] = json!(m.axis.as_ref().map(|r| reference_text(s, r)));
            row["ratios"] = json!(m.ratios.iter().map(|r| num(*r)).collect::<Vec<_>>());
        }
        _ => {}
    }
}

/// The data of a pattern or mirror, for an agent.
/// A thread a pattern copied: the thread, the pattern, the instance, the
/// face of the copy carrying it, where it starts and runs.
pub(super) fn thread_copy_json(s: &Session, c: &kangal_core::build::ThreadCopy) -> Value {
    let g = &c.geometry;
    json!({
        "thread": feature_name(s, c.thread),
        "pattern": feature_name(s, c.pattern),
        "instance": c.number,
        "face": c.face.map(|f| sub_text(s, c.pattern, &SubName::Face(f))),
        "start": [num(g.origin.x), num(g.origin.y), num(g.origin.z)],
        "direction": [num(g.direction.x), num(g.direction.y), num(g.direction.z)],
        "hand": if g.left_handed { "left" } else { "right" },
    })
}

pub(super) fn pattern_json(s: &Session, kind: &FeatureKind, row: &mut Value, id: FeatureId) {
    // The values its mode derives, as the parameters and the dialog show
    // them (T19-b: the tree showed the last typed angle and total).
    let mut derived = kind.clone();
    kangal_core::params::fields::derive(&mut derived);
    let kind = &derived;
    // The threads it carried to its copies (thread_tap.md, "Patterns").
    row["threads"] = json!(s
        .cx
        .build
        .thread_copies
        .iter()
        .filter(|c| c.pattern == id)
        .map(|c| thread_copy_json(s, c))
        .collect::<Vec<_>>());
    let objects = kind.pattern_objects();
    row["objects"] = if objects.is_empty() {
        json!("current solid")
    } else {
        json!(objects
            .iter()
            .map(|&o| feature_name(s, o))
            .collect::<Vec<_>>())
    };
    row["instances"] = json!(kind.pattern_count().or_else(|| match kind {
        FeatureKind::UserPattern(_) => {
            kangal_core::pattern::user_instance_count(&s.cx.doc, &s.cx.build, id)
        }
        _ => None,
    }));
    row["skipped"] = json!(kind.pattern_skipped());
    let direction = |d: &kangal_core::doc::PatternDirection| {
        json!({
            "mode": format!("{:?}", d.mode),
            "instances": d.instances,
            "spacing": num(d.spacing),
            "length": num(d.length),
            "reference": d.reference.as_ref().map(|r| reference_text(s, r)),
            "reversed": d.reversed,
            "row": d.row,
        })
    };
    match kind {
        FeatureKind::RectPattern(p) => {
            row["first"] = direction(&p.first);
            row["second"] = direction(&p.second);
            row["keep_specs"] = json!(p.keep_specs);
            part_options::rect_pattern(p, row);
        }
        FeatureKind::CircPattern(p) => {
            row["mode"] = json!(format!("{:?}", p.mode));
            row["angle"] = num(p.angle.to_degrees());
            row["total"] = num(p.total.to_degrees());
            row["axis"] = json!(p.axis.as_ref().map(|r| reference_text(s, r)));
            row["reversed"] = json!(p.reversed);
            row["crown"] = json!({
                "circles": p.crown.circles,
                "mode": format!("{:?}", p.crown.mode),
                "spacing": num(p.crown.spacing),
                "thickness": num(p.crown.thickness),
                "radial_alignment": p.crown.radial_alignment,
                "row": p.crown.row,
            });
            row["row"] = json!(p.row);
            part_options::circ_pattern(p, row);
            row["keep_specs"] = json!(p.keep_specs);
        }
        FeatureKind::UserPattern(p) => {
            row["positions"] = json!(p.positions.map(|sk| feature_name(s, sk)));
            row["anchor"] = json!(p.anchor.as_ref().map(|r| reference_text(s, r)));
            row["keep_specs"] = json!(p.keep_specs);
            if let Some(places) = &p.places {
                part_options::places(s, places, row);
            }
        }
        FeatureKind::Mirror(m) => {
            row["element"] = json!(reference_text(s, &m.element));
            row["sheet"] = json!(m.sheet);
        }
        _ => {}
    }
    if let Some(rules) = kind.copy_rules().filter(|r| !r.is_default()) {
        part_options::copy_rules(s, rules, row);
    }
}

pub(super) fn support_text(s: &Session, support: &Support) -> String {
    match support {
        Support::Plane(id) => feature_name(s, *id),
        Support::Face(face) => format!(
            "{}/{}",
            feature_name(s, face.feature),
            sub_text_short(s, face.feature, &SubName::Face(*face))
        ),
        Support::Frame { system, part } => {
            s.frame_name(&kangal_core::reference::FrameRef::of(*system, *part))
        }
        Support::TangentAt { face, at } => format!(
            "tangent to {}/{} at ({}, {}, {})",
            feature_name(s, face.feature),
            sub_text_short(s, face.feature, &SubName::Face(*face)),
            num(at[0]),
            num(at[1]),
            num(at[2])
        ),
    }
}
