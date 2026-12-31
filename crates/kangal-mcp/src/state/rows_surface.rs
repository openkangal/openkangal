// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tree row fields of wireframe and surface features.

use super::*;

/// The names of the elements a list box holds.
fn texts(s: &Session, refs: &[Reference]) -> Vec<String> {
    refs.iter().map(|r| reference_text(s, r)).collect()
}

pub(super) fn surface_row(s: &Session, f: &kangal_core::doc::Feature, row: &mut Value) -> bool {
    match &f.kind {
        FeatureKind::Extract(x) => {
            row["elements"] = json!(x
                .elements
                .iter()
                .map(|r| reference_text(s, r))
                .collect::<Vec<_>>());
            row["complement"] = json!(x.complement);
            row["angle"] = json!(num(x.angle.to_degrees()));
            // What the update made of them: sheet, wire or points.
            row["result"] = json!(s.result_kind(f.id).map(body_kind_name));
        }
        FeatureKind::SurfaceExtrude(x) => {
            row["sketch"] = json!(x.sketch.map(|f| feature_name(s, f)));
            row["curves"] = json!(texts(s, &x.curves));
            row["limit1"] = num(x.first);
            row["limit2"] = num(x.second_length());
            row["reversed"] = json!(x.reversed);
            row["mirrored"] = json!(x.mirrored);
            row["up_to"] = json!(x.up_to.as_ref().map(|r| reference_text(s, r)));
            row["up_to_second"] = json!(x.up_to_second.as_ref().map(|r| reference_text(s, r)));
            row["direction"] = json!(x.direction.as_ref().map(|r| reference_text(s, r)));
            row["result"] = json!(s.result_kind(f.id).map(body_kind_name));
        }
        FeatureKind::SurfaceRevolve(x) => {
            let r = &x.revolution;
            row["sketch"] = json!(x.sketch().map(|f| feature_name(s, f)));
            row["curves"] = json!(texts(s, &x.curves));
            row["first_angle"] = num(r.first.to_degrees());
            row["second_angle"] = num(r.second.to_degrees());
            row["up_to"] = json!(x.up_to.as_ref().map(|r| reference_text(s, r)));
            row["up_to_second"] = json!(x.up_to_second.as_ref().map(|r| reference_text(s, r)));
            row["reversed"] = json!(r.reversed);
            row["result"] = json!(s.result_kind(f.id).map(body_kind_name));
        }
        FeatureKind::Network(x) => {
            row["first"] = json!(texts(s, &x.first));
            row["second"] = json!(texts(s, &x.second));
            row["supports"] = json!(texts(s, &x.supports));
            row["tolerance"] = num(x.tolerance);
            row["result"] = json!(s.result_kind(f.id).map(body_kind_name));
        }
        FeatureKind::Corner(x) => {
            row["first"] = json!(x.first.as_ref().map(|r| reference_text(s, r)));
            row["second"] = json!(x.second.as_ref().map(|r| reference_text(s, r)));
            row["radius"] = num(x.radius);
            row["solution"] = json!(x.solution + 1);
            let own = x.own.iter().map(|c| json!([c.point + 1, num(c.radius)]));
            row["own_radii"] = json!(own.collect::<Vec<_>>());
            row["trim_first"] = json!(x.trim_first);
            row["trim_second"] = json!(x.trim_second);
            row["seen_along"] = json!(x.seen.as_ref().map(|r| reference_text(s, r)));
            row["bend_grows_evenly"] = json!(x.soft);
            row["result"] = json!(s.result_kind(f.id).map(body_kind_name));
        }
        FeatureKind::Deform(x) => {
            row["shape"] = json!(format!("{:?}", x.kind));
            row["element"] = json!(x.element.as_ref().map(|r| reference_text(s, r)));
            row["whole_skin"] = json!(x.skin);
            row["axis"] = json!(x.axis.as_ref().map(|r| reference_text(s, r)));
            row["direction"] = json!(x.direction.as_ref().map(|r| reference_text(s, r)));
            row["point"] = json!(x.center.as_ref().map(|r| reference_text(s, r)));
            row["reversed"] = json!(x.reversed);
            row["from_middle"] = json!(x.from_middle);
            row["to_ends"] = json!(x.to_ends);
            use kangal_core::shaping::DeformKind;
            if matches!(x.kind, DeformKind::Flow | DeformKind::FlowSurface) {
                row["onto"] = json!(x.onto.as_ref().map(|r| reference_text(s, r)));
                row["base"] = json!(x.base.as_ref().map(|r| reference_text(s, r)));
                row["stretch"] = json!(x.stretch);
            } else if x.kind == DeformKind::Size {
                row["factors"] = json!(x.sizes.map(num));
            } else if x.kind == DeformKind::Cage {
                let moved = x.cage.iter().map(|c| json!([c.point + 1, c.by.map(num)]));
                row["cage"] = json!(moved.collect::<Vec<_>>());
                row["cage_sides"] = json!(x.cage_sides);
                row["cage_local"] = json!(x.cage_local);
                row["cage_axes"] = json!(x.cage_frame.as_ref().map(|r| reference_text(s, r)));
                let held = x.held.iter().map(|r| reference_text(s, r));
                row["held"] = json!(held.collect::<Vec<_>>());
                if !x.held.is_empty() {
                    row["hold"] = json!(format!("{:?}", x.hold));
                    row["reach"] = num(x.radius);
                }
            } else if x.kind == DeformKind::Raise {
                row["outline"] = json!(x.outline.as_ref().map(|r| reference_text(s, r)));
                row["height"] = num(x.distance);
                row["soft_edge"] = num(x.soft);
            } else if x.kind == DeformKind::Bulge {
                row["height"] = num(x.distance);
            } else if x.kind == DeformKind::Carry {
                let text = |all: &[Reference]| -> Vec<String> {
                    all.iter().map(|r| reference_text(s, r)).collect()
                };
                row["from"] = json!(text(&x.from));
                row["to"] = json!(text(&x.to));
                row["reach"] = json!(x.fades.then(|| num(x.radius)));
            } else if x.kind == DeformKind::Cure {
                let c = &x.cure;
                row["held"] = json!(x.base.as_ref().map(|r| reference_text(s, r)));
                row["growth_along_through_1e-6_per_K"] = json!(c.growth.map(num));
                row["cooled_K"] = num(c.cooled);
                row["shrink_along_through_percent"] = json!(c.shrink.map(num));
                row["tool_growth_1e-6_per_K"] = num(c.tool);
                row["tool_warmed_K"] = num(c.warmed);
                row["right_angle_measured_to_close_deg"] = num(c.measured.to_degrees());
                row["right_angle_in_tool_deg"] = num(c.right_angle()[1]);
            } else if x.kind.turns() {
                row["angle"] = num(x.angle.to_degrees());
            } else if x.kind.scales() {
                row["factor"] = num(x.factor);
            } else {
                row["distance"] = num(x.distance);
                row["reach"] = num(x.radius);
            }
            row["result"] = json!(s.result_kind(f.id).map(body_kind_name));
        }
        FeatureKind::Near(x) => {
            row["element"] = json!(x.element.as_ref().map(|r| reference_text(s, r)));
            row["near"] = json!(x.near.as_ref().map(|r| reference_text(s, r)));
            row["furthest"] = json!(x.furthest);
            row["result"] = json!(s.result_kind(f.id).map(body_kind_name));
        }
        FeatureKind::SurfacePattern(x) => {
            row["element"] = json!(x.element.as_ref().map(|r| reference_text(s, r)));
            row["direction"] = json!(x.direction.as_ref().map(|r| reference_text(s, r)));
            row["round"] = json!(x.round && x.by.is_none());
            row["instances"] = json!(x.count);
            row["reversed"] = json!(x.reversed);
            if !x.points.is_empty() {
                let points = x.points.iter().map(|r| reference_text(s, r));
                row["points"] = json!(points.collect::<Vec<_>>());
                row["anchor"] = json!(x.anchor.as_ref().map(|r| reference_text(s, r)));
            }
            if let Some(r) = &x.curve {
                row["curve"] = json!(reference_text(s, r));
                row["turning"] = json!(x.turning);
            }
            row["left_out"] = json!(x.left_out);
            if x.round {
                row["whole_turn"] = json!(x.whole_turn);
                row["angle"] = num(x.angle.to_degrees());
            } else {
                row["spacing"] = num(x.spacing);
            }
            if let Some(r) = &x.direction2 {
                row["direction2"] = json!(reference_text(s, r));
                row["rows"] = json!(x.count2);
                row["row_spacing"] = num(x.spacing2);
                row["staggered"] = json!(x.staggered);
            }
            row["result"] = json!(s.result_kind(f.id).map(body_kind_name));
        }
        FeatureKind::Untrim(x) => {
            row["element"] = json!(x.element.as_ref().map(|r| reference_text(s, r)));
            row["others"] = json!(x.more.len());
            row["holes_only"] = json!(x.holes_only);
            row["result"] = json!(s.result_kind(f.id).map(body_kind_name));
        }
        FeatureKind::Circle(x) => {
            row["mode"] = json!(format!("{:?}", x.mode));
            row["radius"] = num(x.radius);
            row["whole"] = json!(x.whole);
            row["start_angle"] = num(x.start.to_degrees());
            row["end_angle"] = num(x.end.to_degrees());
            row["result"] = json!(s.result_kind(f.id).map(body_kind_name));
        }
        FeatureKind::Helix(x) => {
            row["start"] = json!(x.start.as_ref().map(|r| reference_text(s, r)));
            row["axis"] = json!(x.axis.as_ref().map(|r| reference_text(s, r)));
            row["pitch"] = num(x.pitch);
            row["height"] = num(x.height);
            row["clockwise"] = json!(x.clockwise);
            row["start_angle"] = num(x.start_angle.to_degrees());
            row["taper"] = num(x.taper.to_degrees());
            row["inward"] = json!(x.inward);
            row["type"] = json!(format!("{:?}", x.kind));
            row["revolutions"] = num(x.revolutions);
            row["end_pitch"] = json!(x.end_pitch);
            let part = |p: &kangal_core::spring::HelixPart| json!([p.turns, p.pitch, p.pitch_end]);
            row["parts"] = json!(x.coils.iter().map(part).collect::<Vec<_>>());
            row["profile"] = json!(x.profile.as_ref().map(|r| reference_text(s, r)));
            row["result"] = json!(s.result_kind(f.id).map(body_kind_name));
        }
        FeatureKind::Spline(x) => {
            row["points"] = json!(x
                .points
                .iter()
                .map(|r| reference_text(s, r))
                .collect::<Vec<_>>());
            row["start_tangent"] = json!(x.start_tangent.as_ref().map(|r| reference_text(s, r)));
            row["end_tangent"] = json!(x.end_tangent.as_ref().map(|r| reference_text(s, r)));
            row["tangents"] = json!(x
                .tangents
                .iter()
                .map(|t| json!({"point": t.point, "direction": reference_text(s, &t.direction)}))
                .collect::<Vec<_>>());
            row["closed"] = json!(x.closed);
            row["way"] = json!(format!("{:?}", x.way));
            row["degree"] = json!(x.degree);
            row["parameter"] = json!(x.parameter);
            row["start_takes"] = json!(format!("{:?}", x.start_as));
            row["end_takes"] = json!(format!("{:?}", x.end_as));
            row["support"] = json!(x.support.as_ref().map(|r| reference_text(s, r)));
            row["result"] = json!(s.result_kind(f.id).map(body_kind_name));
        }
        FeatureKind::Parallel(x) => {
            row["curve"] = json!(x.curve.as_ref().map(|r| reference_text(s, r)));
            row["support"] = json!(x.support.as_ref().map(|r| reference_text(s, r)));
            row["offset"] = num(x.distance);
            row["reversed"] = json!(x.reversed);
            row["geodesic"] = json!(x.geodesic);
            row["both_sides"] = json!(x.both_sides);
            row["result"] = json!(s.result_kind(f.id).map(body_kind_name));
        }
        FeatureKind::Sweep(x) => {
            let text = |r: &Option<Reference>| json!(r.as_ref().map(|r| reference_text(s, r)));
            row["type"] = json!(format!("{:?}", x.kind));
            row["profile"] = text(&x.profile);
            row["guide"] = text(&x.guide);
            row["guide2"] = text(&x.guide2);
            row["guide3"] = text(&x.guide3);
            row["radius"] = num(x.radius);
            row["guide4"] = text(&x.guide4);
            row["guide5"] = text(&x.guide5);
            row["spine"] = text(&x.spine);
            row["support"] = text(&x.support);
            row["support2"] = text(&x.support2);
            row["laws"] = json!({
                "angle": text(&x.angle_by),
                "radius": text(&x.radius_by),
                "length1": text(&x.length1_by),
                "length2": text(&x.length2_by),
                "draft": text(&x.draft_by),
                "parameter": text(&x.parameter_by),
            });
            row["draft"] = json!({
                "start": num(x.draft.to_degrees()),
                "end": num(x.draft_end.to_degrees()),
                "law": format!("{:?}", x.draft_law),
                "wall": x.wall,
            });
            row["places"] = json!(x
                .places
                .iter()
                .map(|p| json!({
                    "at": reference_text(s, &p.at),
                    "angle": num(p.angle.to_degrees()),
                    "radius": num(p.radius),
                }))
                .collect::<Vec<_>>());
            row["lighter_within"] = num(x.lighter);
            if x.kind == kangal_core::gsd_surface::SweepType::Explicit {
                let c = &x.carry;
                row["held_by"] = json!(format!("{:?}", c.hold));
                row["width_only"] = json!(c.width_only);
                row["scale"] = json!({
                    "start": num(c.scale),
                    "end": num(c.scale_end),
                    "law": format!("{:?}", c.scale_law),
                    "by": text(&c.scale_by),
                });
                row["moved"] = json!(c.moved);
                row["anchors"] = json!([text(&c.anchor), text(&c.anchor2)]);
                row["leave_folds"] = json!(c.leave_folds);
            }
            row["parameter"] = num(x.parameter);
            row["limits"] = json!([text(&x.limit1), text(&x.limit2)]);
            row["smoothed_within"] = num(x.smooth);
            row["solution"] = json!(x.solution);
            row["result"] = json!(s.result_kind(f.id).map(body_kind_name));
        }
        FeatureKind::MultiSectionsSurface(x) => {
            row["sections"] = json!(x
                    .sections
                    .iter()
                    .map(|c| json!({"curve": reference_text(s, &c.curve), "closing": c.closing, "reversed": c.reversed, "tangent": c.tangent.as_ref().map(|r| reference_text(s, r)), "curvature": c.curvature, "closing_at": c.closing_at.as_ref().map(|r| reference_text(s, r)), "tension": num(c.tension)}))
                    .collect::<Vec<_>>());
            row["coupling"] = json!(format!("{:?}", x.coupling));
            row["spine"] = json!(x.spine.as_ref().map(|r| reference_text(s, r)));
            row["past_start"] = json!(x.past_start);
            row["guide_supports"] = json!(texts(s, &x.guide_supports));
            row["guides_curved"] = json!(x.guides_curved);
            row["lighter_within"] = num(x.lighter);
            row["can_be_laid_flat"] = json!(x.unrolls.map(|u| json!({"pieces": u.pieces})));
            row["smoothed_within"] = num(x.smooth);
            row["past_end"] = json!(x.past_end);
            row["couplings"] = json!(x
                .couplings
                .iter()
                .map(|c| c.iter().map(|r| reference_text(s, r)).collect::<Vec<_>>())
                .collect::<Vec<_>>());
            row["result"] = json!(s.result_kind(f.id).map(body_kind_name));
        }
        FeatureKind::Fill(x) => {
            row["boundary"] = json!(x
                .boundary
                .iter()
                .map(|r| reference_text(s, r))
                .collect::<Vec<_>>());
            row["continuity"] = json!(format!("{:?}", x.continuity));
            row["sides"] = json!(x
                .sides
                .iter()
                .map(|side| {
                    json!({
                        "curve": reference_text(s, &side.curve),
                        "support": side.support.as_ref().map(|r| reference_text(s, r)),
                        "continuity": side.continuity.map(|c| format!("{c:?}")),
                        "tension": side.tension.map(num),
                    })
                })
                .collect::<Vec<_>>());
            row["passing"] = json!(x.points().map(|r| reference_text(s, r)).collect::<Vec<_>>());
            row["one_face"] = json!(x.one_face);
            row["light"] = json!(x
                .light
                .map(|l| json!({"count": l.count, "degree": l.degree})));
            let texts = |all: &[kangal_core::doc::Reference]| -> Vec<_> {
                all.iter().map(|r| reference_text(s, r)).collect()
            };
            row["least_bend"] = json!((x.even.as_ref())
                .map(|e| json!({"free": texts(&e.free), "openings": texts(&e.holes)})));
            row["joint_of_ducts"] = json!(x.joint);
            row["tension"] = num(x.tension);
            row["result"] = json!(s.result_kind(f.id).map(body_kind_name));
        }
        FeatureKind::SurfaceFillet(x) => {
            let side = |e: &kangal_core::surface_fillet::FilletSupport| {
                json!({
                    "surface": e.surface.as_ref().map(|r| reference_text(s, r)),
                    "reversed": e.reversed,
                })
            };
            row["first"] = side(&x.first);
            row["second"] = side(&x.second);
            row["radius"] = num(x.radius);
            row["section"] = json!(format!("{:?}", x.section));
            row["trim"] = json!(x.trims());
            row["size"] = json!(format!("{:?}", x.size));
            row["end_radius"] = num(x.end_radius);
            row["width"] = num(x.width);
            row["middle"] = json!(x.middle.as_ref().map(side));
            row["hold"] = json!(x
                .hold
                .iter()
                .map(|r| reference_text(s, r))
                .collect::<Vec<_>>());
            row["stops"] = json!(x
                .stops
                .iter()
                .map(|r| reference_text(s, r))
                .collect::<Vec<_>>());
            row["long"] = json!(x.long);
            row["result"] = json!(s.result_kind(f.id).map(body_kind_name));
        }
        FeatureKind::SkinFillet(x) => {
            let e = &x.fillet;
            row["surface"] = json!(x.surface.as_ref().map(|r| reference_text(s, r)));
            row["edges"] = json!(e.objects.len());
            row["radius"] = num(e.radius);
            row["size"] = json!(format!("{:?}", e.options.size));
            row["width"] = num(e.options.width);
            row["section"] = json!(format!("{:?}", e.options.section));
            let points = e.variable.iter().flat_map(|v| &v.points);
            row["radii"] = json!(points.map(|p| num(p.radius)).collect::<Vec<_>>());
            row["result"] = json!(s.result_kind(f.id).map(body_kind_name));
        }
        FeatureKind::SurfaceCheck(x) => {
            row["analysis"] = json!(format!("{:?}", x.kind));
            let names = x.elements.iter().map(|&f| feature_name(s, f));
            row["elements"] = json!(names.collect::<Vec<_>>());
            row["direction"] = json!(x.direction.as_ref().map(|r| reference_text(s, r)));
            row["shown"] = json!(x.shown);
            skin_check_row(s, x, row);
        }
        FeatureKind::Law(x) => {
            row["output"] = json!(format!("{:?}", x.output));
            match &x.curves {
                None => row["formula"] = json!(x.body.shown(&s.cx.doc)),
                Some(c) => {
                    let text =
                        |r: &Option<Reference>| json!(r.as_ref().map(|r| reference_text(s, r)));
                    row["reference"] = text(&c.reference);
                    row["definition"] = text(&c.definition);
                    row["scale"] = num(c.scale);
                }
            }
        }
        FeatureKind::CurveSmooth(x) => {
            row["curve"] = json!(x.curve.as_ref().map(|r| reference_text(s, r)));
            row["deviation"] = num(x.deviation);
            row["way"] = json!(format!("{:?}", x.way));
            row["corners_only"] = json!(x.corners_only);
            row["ends"] = json!(format!("{:?}", x.ends));
            row["result"] = json!(s.result_kind(f.id).map(body_kind_name));
        }
        FeatureKind::TableCurve(x) => {
            let text = |r: &Option<Reference>| json!(r.as_ref().map(|r| reference_text(s, r)));
            row["points"] = json!(x.points().map(|t| t.points.len()).ok());
            row["file"] = json!(x.file);
            row["columns"] = json!(x.columns);
            row["unit"] = json!(format!("{:?}", x.unit));
            row["way"] = json!(format!("{:?}", x.way));
            row["tolerance"] = num(x.tolerance);
            row["closed"] = json!(x.closed);
            row["corners"] = json!(x.corners);
            row["start"] = text(&x.start);
            row["end"] = text(&x.end);
            row["plane"] = text(&x.plane);
            row["at"] = json!(x.at);
            row["scale"] = num(x.scale);
            row["angle"] = num(x.angle.to_degrees());
            row["mirrored"] = json!(x.mirrored);
            if let Some(cam) = &x.cam {
                let rows = cam.rows.iter().map(|[a, s]| [a.to_degrees(), *s]);
                row["cam"] = json!({
                    "rows": rows.collect::<Vec<_>>(),
                    "between": format!("{:?}", cam.between),
                    "base": cam.base,
                    "roller": cam.roller,
                    "beside": cam.beside,
                    "clockwise": cam.clockwise,
                });
            }
            row["surface"] = json!(x.sheet.map(|t| {
                json!({"per_row": t.per_row, "closed": t.closed, "degree": t.degree})
            }));
            row["result"] = json!(s.result_kind(f.id).map(body_kind_name));
        }
        FeatureKind::CageSkin(x) => {
            row["points"] = json!(x
                .cage
                .points
                .iter()
                .map(|p| p.to_array())
                .collect::<Vec<_>>());
            row["faces"] = json!(x.cage.faces);
            row["sharp"] = json!((x.cage.creases.iter())
                .map(|c| json!({"edge": c.edge, "sharpness": c.sharp}))
                .collect::<Vec<_>>());
            row["corners"] = json!(x.cage.corners);
            row["mirror"] = json!(x.mirror.as_ref().map(|r| reference_text(s, r)));
            row["sharp_middle"] = json!(x.sharp_middle);
            row["rounds"] = json!(x.rounds);
            row["through_points"] = json!(x.through);
            row["result"] = json!(s.result_kind(f.id).map(body_kind_name));
        }
        FeatureKind::FormFinding(x) => {
            let texts = |refs: &[Reference]| {
                json!(refs
                    .iter()
                    .map(|r| reference_text(s, r))
                    .collect::<Vec<_>>())
            };
            row["form"] = json!(format!("{:?}", x.kind));
            row["boundary"] = texts(&x.boundary);
            row["second"] = texts(&x.second);
            row["corners_only"] = json!(x.corners_only);
            row["direction"] = json!(x.direction.as_ref().map(|r| reference_text(s, r)));
            row["tension"] = num(x.tension);
            row["cross_tension"] = num(x.across);
            row["pressure"] = num(x.pressure);
            row["cable"] = num(x.cable);
            row["rise"] = num(x.rise);
            row["cells"] = json!(x.cells);
            row["result"] = json!(s.result_kind(f.id).map(body_kind_name));
        }
        FeatureKind::Develop(x) => {
            let text = |r: &Option<Reference>| json!(r.as_ref().map(|r| reference_text(s, r)));
            row["way"] = json!(format!("{:?}", x.way));
            row["curve"] = text(&x.curve);
            row["surface"] = text(&x.surface);
            row["plane"] = text(&x.plane);
            row["point"] = text(&x.point);
            row["direction"] = text(&x.direction);
            row["mirrored"] = json!(x.mirrored);
            row["least_stretch"] = json!(x.stretch.is_some());
            row["keep_lengths"] = text(&x.stretch.as_ref().and_then(|t| t.keep.clone()));
            row["result"] = json!(s.result_kind(f.id).map(body_kind_name));
        }
        FeatureKind::Sphere(x) => {
            row["center"] = json!(x.center.as_ref().map(|r| reference_text(s, r)));
            row["radius"] = num(x.radius);
            row["whole"] = json!(x.whole);
            row["parallel_start"] = num(x.parallel_start.to_degrees());
            row["parallel_end"] = num(x.parallel_end.to_degrees());
            row["meridian_start"] = num(x.meridian_start.to_degrees());
            row["meridian_end"] = num(x.meridian_end.to_degrees());
            row["result"] = json!(s.result_kind(f.id).map(body_kind_name));
        }
        FeatureKind::Cylinder(x) => {
            row["point"] = json!(x.point.as_ref().map(|r| reference_text(s, r)));
            row["direction"] = json!(x.direction.as_ref().map(|r| reference_text(s, r)));
            row["radius"] = num(x.radius);
            row["length1"] = num(x.first);
            row["length2"] = num(x.second_length());
            row["mirrored"] = json!(x.mirrored);
            row["result"] = json!(s.result_kind(f.id).map(body_kind_name));
        }
        FeatureKind::Polyline(x) => {
            row["points"] = json!(x
                .points
                .iter()
                .map(|r| reference_text(s, r))
                .collect::<Vec<_>>());
            row["radius"] = num(x.radius);
            row["closed"] = json!(x.closed);
            row["corner_radii"] = json!(x
                .corners
                .iter()
                .map(|c| json!({ "point": c.point, "radius": num(c.radius) }))
                .collect::<Vec<_>>());
            row["result"] = json!(s.result_kind(f.id).map(body_kind_name));
        }
        FeatureKind::Intersection(x) => {
            row["first"] = json!(reference_text(s, &x.first));
            row["second"] = json!(reference_text(s, &x.second));
            row["extended"] = json!([x.extend_first, x.extend_second]);
            row["passing"] = json!(x.passing);
            row["area"] = json!(x.area);
            row["result"] = json!(s.result_kind(f.id).map(body_kind_name));
        }
        FeatureKind::Projection(x) => {
            row["projected"] = json!(x
                .projected
                .iter()
                .map(|r| reference_text(s, r))
                .collect::<Vec<_>>());
            row["support"] = json!(reference_text(s, &x.support));
            row["nearest"] = json!(x.nearest);
            row["smooth"] = num(x.smooth);
            row["smooth_curvature"] = json!(x.smooth_curvature);
            row["direction"] = json!(x.direction.as_ref().map(|r| reference_text(s, r)));
            row["result"] = json!(s.result_kind(f.id).map(body_kind_name));
        }
        FeatureKind::Boundary(x) => {
            row["from"] = json!(reference_text(s, &x.from));
            row["propagation"] = json!(format!("{:?}", x.propagation));
            row["limits"] = json!(texts(s, &x.limits));
            row["other_part"] = json!(x.other_part);
            row["result"] = json!(s.result_kind(f.id).map(body_kind_name));
        }
        FeatureKind::Join(x) => {
            row["elements"] = json!(x
                .elements
                .iter()
                .map(|r| reference_text(s, r))
                .collect::<Vec<_>>());
            row["connexity"] = json!(x.connexity);
            row["tangency"] = json!(x.tangency);
            row["tangency_angle_deg"] = num(x.angle.to_degrees());
            row["left_out"] = json!(texts(s, &x.left_out));
            row["merging_distance"] = num(x.distance);
            row["result"] = json!(s.result_kind(f.id).map(body_kind_name));
        }
        FeatureKind::Healing(x) => {
            row["elements"] = json!(x
                .elements
                .iter()
                .map(|r| reference_text(s, r))
                .collect::<Vec<_>>());
            row["merging_distance"] = num(x.distance);
            row["continuity"] = json!(format!("{:?}", x.continuity));
            let list =
                |rs: &[Reference]| rs.iter().map(|r| reference_text(s, r)).collect::<Vec<_>>();
            row["sharp"] = json!(list(&x.sharp));
            row["frozen"] = json!(list(&x.frozen));
            row["clean"] = json!(x.clean);
            row["result"] = json!(s.result_kind(f.id).map(body_kind_name));
        }
        FeatureKind::Invert(x) => {
            row["element"] = json!(reference_text(s, &x.element));
            row["result"] = json!(s.result_kind(f.id).map(body_kind_name));
        }
        FeatureKind::Disassemble(x) => {
            row["element"] = json!(reference_text(s, &x.element));
            row["mode"] = json!(if x.cells { "all_cells" } else { "domains_only" });
            row["index"] = json!(x.index);
            row["result"] = json!(s.result_kind(f.id).map(body_kind_name));
        }
        FeatureKind::Moved(x) => {
            use kangal_core::operations::Motion;
            row["element"] = json!(reference_text(s, &x.element));
            match &x.motion {
                Motion::Translation(t) => {
                    row["motion"] = json!("translate");
                    row["vector_definition"] = json!(format!("{:?}", t.mode));
                    row["direction"] = json!(t.direction.as_ref().map(|r| reference_text(s, r)));
                    row["distance"] = num(t.distance);
                    row["vector"] = v3(t.vector);
                }
                Motion::Rotation(r) => {
                    row["motion"] = json!("rotate");
                    row["axis"] = json!(r.axis.as_ref().map(|a| reference_text(s, a)));
                    row["angle"] = num(r.angle.to_degrees());
                }
                Motion::Symmetry(y) => {
                    row["motion"] = json!("symmetry");
                    row["reference"] = json!(reference_text(s, &y.reference));
                }
                Motion::Scaling(c) => {
                    row["motion"] = json!("scaling");
                    row["reference"] = json!(reference_text(s, &c.reference));
                    row["ratio"] = num(c.ratio);
                }
            }
            row["result"] = json!(s.result_kind(f.id).map(body_kind_name));
        }
        FeatureKind::Split(x) => {
            row["cutter"] = json!(x.cutter.as_ref().map(|r| reference_text(s, r)));
            if !x.more.is_empty() {
                let more = x.more.iter().map(|t| reference_text(s, &t.cutter));
                row["more"] = json!(more.collect::<Vec<_>>());
            }
            if x.all {
                row["gap"] = num(x.gap);
                row["pieces"] = json!(s
                    .cx
                    .doc
                    .pieces_of(f.id)
                    .iter()
                    .map(|p| p.0)
                    .collect::<Vec<_>>());
            }
        }
        FeatureKind::Piece(x) => {
            row["of"] = json!(x.of.0);
            row["behind"] = json!(x.behind);
        }
        FeatureKind::ThickSurface(x) => {
            row["first"] = num(x.first);
            row["second"] = num(x.second);
            row["surface"] = json!(x.surface.as_ref().map(|r| reference_text(s, r)));
            row["corners"] = json!(x.corners);
            if !x.others.is_empty() {
                let own = x.others.iter().map(|o| {
                    json!({
                        "face": sub_text(s, f.id, &SubName::Face(o.face)),
                        "first": num(o.first),
                        "second": num(o.second),
                    })
                });
                row["others"] = json!(own.collect::<Vec<_>>());
            }
        }
        FeatureKind::Layup(x) => {
            row["surface"] = json!(x.surface.as_ref().map(|r| reference_text(s, r)));
            row["direction"] = json!(x.direction.as_ref().map(|r| reference_text(s, r)));
            let contour = |r: &Option<_>| r.as_ref().map(|r| reference_text(s, r));
            row["plies"] = json!(x
                .plies
                .iter()
                .map(|p| json!({
                    "name": p.name,
                    "material": x.materials.get(p.material).map(|m| &m.name),
                    "angle_deg": p.angle,
                    "contour": contour(&p.contour),
                }))
                .collect::<Vec<_>>());
            row["zones"] = json!(x
                .zones
                .iter()
                .map(|z| json!({
                    "name": z.name,
                    "laminate": z.laminate,
                    "contour": contour(&z.contour),
                    "cell": z.cell.map(|c| c.map(|n| n + 1)),
                    "strip_free_share": z.strip.map(num),
                }))
                .collect::<Vec<_>>());
            row["net"] = json!(x.net.curves.each_ref().map(contour));
            if let Some(m) = &x.mirrored {
                let first = s.cx.doc.feature(m.layup).map(|f| f.name.clone());
                row["mirrored"] = json!({"layup": first, "plane": reference_text(s, &m.plane)});
            }
            if let Some(o) = &x.out_of {
                let name = |id| s.cx.doc.feature(id).map(|f| f.name.clone());
                row["out_of"] = json!({
                    "solid": o.solid.and_then(name),
                    "laminate": o.laminate,
                    "inside": num(o.inside),
                    "smallest": num(o.smallest),
                    "covered": o.covered,
                    "squeeze": num(o.squeeze),
                    "left": num(o.left),
                    "core": o.core.map(|c| json!({
                        "plies_under": c.under,
                        "least": num(c.least),
                        "makes_core": c.body,
                    })),
                });
            }
        }
        FeatureKind::CloseSurface(x) => {
            row["surface"] = json!(x.surface.as_ref().map(|r| reference_text(s, r)));
        }
        FeatureKind::SurfaceSplit(x) => {
            row["element"] = json!(x.element.as_ref().map(|r| reference_text(s, r)));
            row["cutter"] = json!(x.cutter.as_ref().map(|r| reference_text(s, r)));
            row["extend_cutter"] = json!(!x.as_it_is);
            if !x.pieces.is_empty() {
                row["kept_pieces"] = json!(x.pieces.iter().map(|p| p.at).collect::<Vec<_>>());
            }
            if !x.more.is_empty() {
                row["more_cutters"] = json!(x
                    .more
                    .iter()
                    .map(|c| reference_text(s, &c.cutter))
                    .collect::<Vec<_>>());
            }
        }
        FeatureKind::Trim(x) => {
            row["first"] = json!(x.first.as_ref().map(|r| reference_text(s, r)));
            row["second"] = json!(x.second.as_ref().map(|r| reference_text(s, r)));
            if !x.more.is_empty() {
                let more = x.more.iter().map(|n| reference_text(s, &n.element));
                row["more"] = json!(more.collect::<Vec<_>>());
            }
            if !x.pieces.is_empty() {
                row["kept_pieces"] = json!(x.pieces);
            }
        }
        FeatureKind::DatumSolid(x) => {
            row["source"] = json!(x.source);
            row["faces"] = json!(x.solid.faces.len());
        }
        FeatureKind::DatumShape(x) => {
            row["source"] = json!(x.source);
            row["faces"] = json!(x.shape.faces.len());
            row["edges"] = json!(x.shape.edges.len());
            row["result"] = json!(s.result_kind(f.id).map(body_kind_name));
            if x.link.is_some() {
                row["link"] = link_json(&x.link);
            }
        }
        FeatureKind::Mesh(x) => {
            row["source"] = json!(x.source);
            row["unit"] = json!(x.unit.id());
            row["triangles"] = json!(x.mesh.triangles.len());
            row["closed"] = json!(x.mesh.is_closed());
        }
        _ => return false,
    }
    true
}
