// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tree row fields of face operations, surface operations, curves, holes,
//! bodies, sketches and reference elements.

use super::*;
use kangal_core::doc::{MoveWay, ProfileSource};

pub(super) fn other_row(s: &Session, f: &kangal_core::doc::Feature, mut row: &mut Value) {
    let id = f.id;
    let doc = &s.cx.doc;
    match &f.kind {
        FeatureKind::RemoveFace(x) => {
            row["faces"] = json!(x
                .faces
                .iter()
                .map(|n| sub_text(s, f.id, &SubName::Face(*n)))
                .collect::<Vec<_>>());
            row["keep"] = json!(x
                .keep
                .iter()
                .map(|n| sub_text(s, f.id, &SubName::Face(*n)))
                .collect::<Vec<_>>());
        }
        FeatureKind::ReplaceFace(x) => {
            row["faces"] = json!(x
                .faces
                .iter()
                .map(|n| sub_text(s, f.id, &SubName::Face(*n)))
                .collect::<Vec<_>>());
            row["surface"] = json!(x.surface.as_ref().map(|r| reference_text(s, r)));
        }
        FeatureKind::MoveFace(x) => {
            row["faces"] = json!(x
                .faces
                .iter()
                .map(|n| sub_text(s, f.id, &SubName::Face(*n)))
                .collect::<Vec<_>>());
            let along = x.along().map(|r| reference_text(s, r));
            match &x.way {
                MoveWay::Shift { distance, .. } => {
                    row["distance"] = num(*distance);
                    row["direction"] = json!(along);
                }
                MoveWay::Turn { angle, .. } => {
                    row["angle"] = num(angle.to_degrees());
                    row["axis"] = json!(along);
                }
                MoveWay::Size { radius } => row["radius"] = num(*radius),
            }
        }
        FeatureKind::RemoveLump(x) => {
            row["faces"] = json!(x
                .faces
                .iter()
                .map(|n| sub_text(s, f.id, &SubName::Face(*n)))
                .collect::<Vec<_>>());
            row["keep"] = json!(x
                .keep
                .iter()
                .map(|n| sub_text(s, f.id, &SubName::Face(*n)))
                .collect::<Vec<_>>());
        }
        FeatureKind::SolidCombine(x) => {
            let profile = |of: Option<FeatureId>, source: &Option<ProfileSource>| {
                let geometry = source.as_ref().and_then(|p| p.geometry());
                geometry.map_or_else(
                    || json!(of.map(|id| feature_name(s, id))),
                    |r| json!(reference_text(s, r)),
                )
            };
            row["first"] = profile(x.first, &x.first_profile);
            row["second"] = profile(x.second, &x.second_profile);
            let text = |r: &Option<Reference>| json!(r.as_ref().map(|r| reference_text(s, r)));
            row["first_direction"] = text(&x.first_direction);
            row["second_direction"] = text(&x.second_direction);
        }
        FeatureKind::MouldHalves(x) => {
            row["body"] = json!(x.body.map(|b| feature_name(s, b)));
            row["pull"] = json!(x.pull.as_ref().map(|r| reference_text(s, r)));
            row["reversed"] = json!(x.reversed);
            row["shrinkage"] = json!(x.shrinkage);
            row["walls"] = json!(x.walls);
            row["surface"] = json!(x.surface.as_ref().map(|r| reference_text(s, r)));
            row["pieces"] = json!(doc.pieces_of(id).iter().map(|p| p.0).collect::<Vec<_>>());
        }
        FeatureKind::SurfaceOffset(x) => {
            let text = |r: &Reference| json!(reference_text(s, r));
            row["mode"] = json!(format!("{:?}", x.mode));
            row["surface"] = json!(x.surface.as_ref().map(|r| reference_text(s, r)));
            row["offset"] = num(x.distance);
            row["reversed"] = json!(x.reversed);
            row["both_sides"] = json!(x.both_sides);
            row["removed"] = json!(x.removed.iter().map(text).collect::<Vec<_>>());
            row["parts"] = json!(x
                    .parts
                    .iter()
                    .map(|p| json!({"face": reference_text(s, &p.face), "variable": p.variable, "offset": num(p.distance)}))
                    .collect::<Vec<_>>());
            row["deviation"] = num(x.deviation);
            row["over_plies_of"] = json!(x.over.as_ref().map(|r| reference_text(s, r)));
            if let Some(l) = &x.along {
                row["along"] = json!({
                    "curve": reference_text(s, &l.along),
                    "law": format!("{:?}", l.law),
                    "end_offset": num(l.end),
                    "by": l.by.as_ref().map(|r| reference_text(s, r)),
                });
            }
            row["result"] = json!(s.result_kind(f.id).map(body_kind_name));
        }
        FeatureKind::Extrapolate(x) => {
            row["extrapolated"] = json!(x.extrapolated.as_ref().map(|r| reference_text(s, r)));
            row["boundary"] = json!(x
                .boundary
                .iter()
                .map(|r| reference_text(s, r))
                .collect::<Vec<_>>());
            row["limit"] = json!(format!("{:?}", x.limit));
            row["length"] = num(x.length);
            row["up_to"] = json!(x.up_to.as_ref().map(|r| reference_text(s, r)));
            row["continuity"] = json!(format!("{:?}", x.continuity));
            row["bend"] = json!(format!("{:?}", x.bend));
            row["normal_extremities"] = json!(x.normal_extremities);
            row["assemble"] = json!(x.assemble);
            row["result"] = json!(s.result_kind(f.id).map(body_kind_name));
        }
        FeatureKind::Blend(x) => {
            let end = |e: &kangal_core::surface_ops::BlendEnd| {
                json!({
                    "curve": e.curve.as_ref().map(|r| reference_text(s, r)),
                    "support": e.support.as_ref().map(|r| reference_text(s, r)),
                    "continuity": format!("{:?}", e.continuity),
                    "tension": num(e.tension),
                    "tension_law": format!("{:?}", e.tension_law),
                    "tension_end": num(e.tension_end),
                    "flip": e.flip,
                    "closing": e.closing.as_ref().map(|r| reference_text(s, r)),
                    "trim": e.trim,
                    "rate": e.rate,
                    "bulge": num(e.bulge),
                    "along_border": e.led,
                })
            };
            row["first"] = end(&x.first);
            row["second"] = end(&x.second);
            row["result"] = json!(s.result_kind(f.id).map(body_kind_name));
        }
        FeatureKind::CurveOffset3D(x) => {
            row["curve"] = json!(x.curve.as_ref().map(|r| reference_text(s, r)));
            row["direction"] = json!(x.direction.as_ref().map(|r| reference_text(s, r)));
            row["offset"] = num(x.distance);
            row["reversed"] = json!(x.reversed);
            row["result"] = json!(s.result_kind(f.id).map(body_kind_name));
        }
        FeatureKind::Combine(x) => {
            let text = |r: &Option<Reference>| json!(r.as_ref().map(|r| reference_text(s, r)));
            row["first"] = text(&x.first);
            row["second"] = text(&x.second);
            row["first_direction"] = text(&x.first_direction);
            row["second_direction"] = text(&x.second_direction);
            row["result"] = json!(s.result_kind(f.id).map(body_kind_name));
        }
        FeatureKind::ReflectLine(x) => {
            row["support"] = json!(x.support.as_ref().map(|r| reference_text(s, r)));
            row["direction"] = json!(x.direction.as_ref().map(|r| reference_text(s, r)));
            row["source"] = json!(x.source.as_ref().map(|r| reference_text(s, r)));
            row["angle"] = num(x.angle.to_degrees());
            row["tangent"] = json!(x.tangent);
            row["result"] = json!(s.result_kind(f.id).map(body_kind_name));
        }
        FeatureKind::Spine(x) => {
            row["sections"] = json!(x
                .sections
                .iter()
                .map(|r| reference_text(s, r))
                .collect::<Vec<_>>());
            row["result"] = json!(s.result_kind(f.id).map(body_kind_name));
        }
        FeatureKind::IsoCurve(x) => {
            row["support"] = json!(x.support.as_ref().map(|r| reference_text(s, r)));
            row["point"] = json!(x.point.as_ref().map(|r| reference_text(s, r)));
            row["swapped"] = json!(x.swapped);
            row["result"] = json!(s.result_kind(f.id).map(body_kind_name));
        }
        FeatureKind::Spiral(x) => {
            let text = |r: &Option<Reference>| json!(r.as_ref().map(|r| reference_text(s, r)));
            row["support"] = text(&x.support);
            row["center"] = text(&x.center);
            row["reference"] = text(&x.reference);
            row["mode"] = json!(format!("{:?}", x.mode));
            row["start_radius"] = num(x.start_radius);
            row["end_radius"] = num(x.end_radius);
            row["revolutions"] = num(x.revolutions);
            row["end_angle"] = num(x.end_angle.to_degrees());
            row["pitch"] = num(x.pitch);
            row["clockwise"] = json!(x.clockwise);
            row["result"] = json!(s.result_kind(f.id).map(body_kind_name));
        }
        FeatureKind::Extremum(x) => {
            let dir = |d: &kangal_core::gsd_wire::ExtremumDirection| {
                json!({
                    "direction": d.direction.as_ref().map(|r| reference_text(s, r)),
                    "max": d.max,
                })
            };
            row["element"] = json!(x.element.as_ref().map(|r| reference_text(s, r)));
            row["first"] = dir(&x.first);
            row["second"] = json!(x.second.as_ref().map(dir));
            row["third"] = json!(x.third.as_ref().map(dir));
            row["result"] = json!(s.result_kind(f.id).map(body_kind_name));
        }
        FeatureKind::ExtremumPolar(x) => {
            let text = |r: &Option<Reference>| json!(r.as_ref().map(|r| reference_text(s, r)));
            row["type"] = json!(format!("{:?}", x.kind));
            row["contour"] = text(&x.contour);
            row["support"] = text(&x.support);
            row["origin"] = text(&x.origin);
            row["reference"] = text(&x.reference);
            row["result"] = json!(s.result_kind(f.id).map(body_kind_name));
        }
        FeatureKind::SewSurface(x) => {
            row["surface"] = json!(x.surface.as_ref().map(|r| reference_text(s, r)));
            row["other_side"] = json!(x.other_side);
        }
        FeatureKind::TritangentFillet(x) => {
            row["faces"] = json!(x
                .faces
                .iter()
                .map(|n| sub_text(s, f.id, &SubName::Face(*n)))
                .collect::<Vec<_>>());
            row["removed"] = json!(x
                .removed
                .iter()
                .map(|n| sub_text(s, f.id, &SubName::Face(*n)))
                .collect::<Vec<_>>());
        }
        FeatureKind::FaceFillet(x) => rows_fillet::face_fillet(s, f.id, row, x),
        FeatureKind::BladedWheel(x) => rows_wheel::bladed_wheel(s, row, x),
        FeatureKind::Volute(x) => rows_wheel::volute(s, row, x),
        FeatureKind::MouldHoles(x) => {
            row["makes"] = json!(format!("{:?}", x.makes));
            row["places"] = json!(x
                .places
                .iter()
                .map(|r| reference_text(s, r))
                .collect::<Vec<_>>());
            row["pull"] = json!(x.pull.as_ref().map(|r| reference_text(s, r)));
            row["reversed"] = json!(x.reversed);
            row["drilled_from"] = json!(format!("{:?}", x.from));
            row["pins_for"] = json!(x.of.map(|of| feature_name(s, of)));
            row["flat_foot"] = json!(x.flat);
        }
        FeatureKind::Lens(x) => rows_lens::lens(s, row, x),
        FeatureKind::StandardPart(x) => rows_standard::standard_part(s, row, x),
        FeatureKind::Frame(x) => rows_frame::frame(s, f.id, row, x),
        FeatureKind::CableBundle(x) => rows_cable::cable_bundle(s, f.id, row, x),
        FeatureKind::PipeRun(x) => rows_pipes::pipe_run(s, f.id, row, x),
        FeatureKind::Hose(x) => rows_pipes::hose(s, f.id, row, x),
        // new-tool: tree json
        FeatureKind::Hole(h) => {
            row["sketch"] = json!(feature_name(s, h.sketch));
            row["type"] = json!(format!("{:?}", h.kind));
            row["diameter"] = num(h.diameter);
            row["extension"] = limit_json(s, &h.limit);
            row["bottom"] = json!(if h.trimmed() {
                "Trimmed".to_string()
            } else {
                format!("{:?}", h.bottom)
            });
            row["reversed"] = json!(h.reversed);
            row["threaded"] = json!(h.thread.threaded);
            part_options::hole(h, &mut row);
            if h.thread.threaded {
                row["thread"] = json!({
                    "diameter": num(h.thread.diameter),
                    "thread_depth": num(h.thread.depth),
                    "pitch": num(h.thread.pitch),
                    "standard": format!("{:?}", h.thread.standard),
                    "left_handed": h.thread.left_handed,
                    "size": crate::state::hole_thread_size(&h.thread),
                });
            }
        }
        kind if kind.is_transformation() => transformation_json(s, kind, &mut row),
        kind if kind.is_pattern() => pattern_json(s, kind, &mut row, id),
        FeatureKind::Body => {
            row["in_work"] = json!(doc.in_work_body() == Some(id));
            row["main"] = json!(doc.main_body() == Some(id));
            row["operated_by"] = json!(doc.operated_by(id).map(|b| feature_name(s, b)));
        }
        FeatureKind::UnionTrim(x) => {
            let faces = |names: &[kangal_core::naming::FaceName]| {
                let text =
                    |n: &kangal_core::naming::FaceName| sub_text(s, f.id, &SubName::Face(*n));
                json!(names.iter().map(text).collect::<Vec<_>>())
            };
            row["body"] = json!(feature_name(s, x.body));
            row["remove"] = faces(&x.remove);
            row["keep"] = faces(&x.keep);
            row["without_middle"] = json!(x.without_middle);
        }
        kind if kind.boolean().is_some() => {
            if let Some((_, body)) = kind.boolean() {
                row["body"] = json!(feature_name(s, body));
            }
        }
        FeatureKind::Sketch(sk) => {
            row["support"] = json!(support_text(s, &sk.support));
            row["elements"] = json!(sk.elements.len());
            row["constraints"] = json!(sk.constraints.len());
        }
        // Geometrical sets and reference elements (features.md §16).
        FeatureKind::GeometricalSet(_) => {
            row["in_work"] = json!(doc.in_work_container() == Some(id));
            row["members"] = json!(doc
                .members(id)
                .iter()
                .map(|&m| feature_name(s, m))
                .collect::<Vec<_>>());
        }
        kind if kind.is_reference_element() => {
            element_json(s, kind, &mut row);
            if let Some(r) = s.cx.build.resolved(id) {
                row["geometry"] = resolved_json(&r);
            }
            row["container"] = json!(doc.container_of(id).map(|c| feature_name(s, c)));
        }
        _ => {}
    }
}
