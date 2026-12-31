// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tree row fields of Artisan, sheet metal, freeform and implicit
//! features.

use super::*;

pub(super) fn model_row(s: &Session, f: &kangal_core::doc::Feature, mut row: &mut Value) -> bool {
    match &f.kind {
        FeatureKind::Artisan(x) => {
            row["nodes"] = json!(x.graph.graph.nodes.len());
            row["wires"] = json!(x.graph.graph.wires.len());
            row["outputs"] = json!(x
                .graph
                .graph
                .outputs
                .iter()
                .map(|o| o.name.clone())
                .collect::<Vec<_>>());
            row["points"] = json!(x.results.all_points().len());
            if let Some(e) = &x.results.error {
                row["graph_error"] = json!(e);
            }
        }
        FeatureKind::SmWallOnEdge(x) => {
            row["height"] = num(x.height);
            row["clearance"] = num(x.clearance);
            row["angle"] = num(x.angle.to_degrees());
            row["reverse"] = json!(x.reverse);
            row["invert"] = json!(x.invert);
            row["place"] = json!(x.place);
            if let Some(by) = &x.angle_by {
                row["angle_by"] = json!(by.face.as_ref().map(|r| reference_text(s, r)));
                row["square_to_it"] = json!(by.square);
            }
            row["radius"] = json!(x.radius);
            row["limits"] = json!(x.limits);
            row["ends"] = json!(x.ends);
            if let Some(u) = &x.up_to {
                row["up_to"] = json!(u.face.as_ref().map(|r| reference_text(s, r)));
                row["up_to_offset"] = num(u.offset);
            }
            row["k_factor"] = json!(x.k_factor);
            row["edges"] = json!(x
                .edges
                .iter()
                .map(|m| sub_text(s, f.id, &SubName::Edge(m.clone())))
                .collect::<Vec<_>>());
        }
        FeatureKind::SmWall(x) => {
            row["sketch"] = json!(x.sketch.map(|id| feature_name(s, id)));
            row["position"] = json!(format!("{:?}", x.position));
            row["invert"] = json!(x.invert);
            row["good_side"] = json!(x.good);
            row["line"] = json!(x.line);
            row["radius"] = json!(x.radius);
        }
        FeatureKind::SmCutout(x) => {
            row["sketch"] = json!(x.sketch.map(|id| feature_name(s, id)));
            row["over_bends"] = json!(x.over_bends);
            row["in_flat"] = json!(x.flat.is_some());
        }
        FeatureKind::SmOutline(x) => {
            row["sketch"] = json!(x.sketch.map(|id| feature_name(s, id)));
        }
        FeatureKind::SmCorners(x) => {
            row["shape"] = json!(x.shape);
            row["size"] = num(x.size);
            row["second"] = json!(x.second);
            row["all"] = json!(x.all);
            row["openings"] = json!(x.openings);
            row["hollow"] = json!(x.hollow);
            row["skip_below"] = num(x.skip_below);
            row["fit"] = json!(x.fit);
            row["corners"] = json!(x
                .corners
                .iter()
                .map(|m| sub_text(s, f.id, &SubName::Edge(m.clone())))
                .collect::<Vec<_>>());
        }
        FeatureKind::SmClose(x) => {
            row["all"] = json!(x.all);
            row["form"] = json!(x.form);
            row["cover"] = num(x.cover);
            row["swap"] = json!(x.swap);
            row["gap"] = num(x.gap);
            let ends = x.ends.iter();
            row["ends"] = json!(ends
                .map(|m| sub_text(s, f.id, &SubName::Edge(m.clone())))
                .collect::<Vec<_>>());
        }
        FeatureKind::SmRolled(x) => {
            row["sketch"] = json!(x.sketch.map(|id| feature_name(s, id)));
            row["size"] = json!(x.size);
            row["length"] = num(x.length);
            row["back"] = num(x.back);
            row["reverse"] = json!(x.reverse);
            row["other_diameter"] = json!(x.other);
            row["level"] = json!(x.level);
            row["slit"] = num(x.slit);
            row["seam"] = num(x.seam.to_degrees());
            row["straight"] = json!(x.straight);
        }
        FeatureKind::SmTransition(x) => {
            row["sketches"] = json!(x.ends.map(|e| e.map(|id| feature_name(s, id))));
            row["folds"] = json!(x.folds);
            row["radius"] = json!(x.radius);
            row["seam"] = num(x.seam.to_degrees());
        }
        FeatureKind::SmFromSolid(x) => {
            row["base"] = json!(x.base.is_some());
            row["open"] = json!(x.open.len());
            row["radius"] = json!(x.radius);
            row["gap"] = json!(x.gap);
        }
        FeatureKind::SmStamp(x) => {
            row["sketch"] = json!(x.sketch.map(|id| feature_name(s, id)));
            row["form"] = json!(x.form);
            row["width"] = num(x.width);
            if x.form.is_long() {
                row["length"] = num(x.length);
            }
            row["depth"] = num(x.depth);
            row["angle"] = num(x.angle.to_degrees());
            row["foot_radius"] = json!(x.foot);
            row["top_radius"] = json!(x.top);
            row["corner_radius"] = json!(x.corner);
            row["gap"] = json!(x.gap);
            row["turn"] = num(x.turn.to_degrees());
            row["reverse"] = json!(x.reverse);
            row["punch"] = json!(x.punch);
        }
        FeatureKind::SmMark(x) => {
            row["sketch"] = json!(x.sketch.map(|id| feature_name(s, id)));
            row["depth"] = num(x.depth);
            row["width"] = num(x.width);
            row["areas"] = json!(x.areas);
            row["text"] = json!(x.text.as_ref().map(|t| &t.text));
            row["reverse"] = json!(x.reverse);
        }
        FeatureKind::SmFlange(x) => {
            if x.shape == kangal_core::doc::SmFlangeShape::Hem {
                row["form"] = json!(x.hem);
                row["gap"] = json!(x.gap);
                row["roll"] = json!(x.roll.map(f64::to_degrees));
                row["flat_length"] = json!(x.flat_length);
            }
            row["length"] = num(x.length);
            // A hem and a tear drop have no angle.
            if let Some(a) = x.angle {
                row["angle"] = num(a.to_degrees());
            }
            row["reverse"] = json!(x.reverse);
            row["radius"] = json!(x.radius);
            row["limits"] = json!(x.limits);
            row["ends"] = json!(x.ends);
            if let Some(u) = &x.up_to {
                row["up_to"] = json!(u.face.as_ref().map(|r| reference_text(s, r)));
                row["up_to_offset"] = num(u.offset);
            }
            row["k_factor"] = json!(x.k_factor);
            row["edges"] = json!(x
                .edges
                .iter()
                .map(|m| sub_text(s, f.id, &SubName::Edge(m.clone())))
                .collect::<Vec<_>>());
        }
        FeatureKind::SmBendFromFlat(x) => {
            row["sketch"] = json!(x.sketch.map(|id| feature_name(s, id)));
            row["angle"] = num(x.angle.to_degrees());
            row["reverse"] = json!(x.reverse);
            row["flip_fixed"] = json!(x.flip_fixed);
            row["radius"] = json!(x.radius);
            row["line"] = json!(x.line);
            row["step"] = json!(x.step);
            let own = x.angles.iter().map(|a| (a.line.0, a.angle.to_degrees()));
            row["own_angles"] = json!(own.collect::<Vec<_>>());
            row["k_factor"] = json!(x.k_factor);
        }
        FeatureKind::SheetMetalParameters(p) => {
            row["thickness"] = num(p.thickness);
            row["bend_radius"] = num(p.bend_radius);
            row["min_bend_radius"] = num(p.min_bend_radius);
            row["k_din"] = json!(p.k_factor == kangal_core::doc::SmKFactor::Din);
            row["k_factor"] = num(p.k(p.bend_radius));
            row["relief_l1"] = num(p.relief_l1);
            row["bend_relief"] = json!(p.extremity);
            row["relief_l2"] = num(p.relief_l2);
            row["k_formula"] = json!(p.k_formula);
            row["bend_table"] = json!(p.bends);
        }
        FeatureKind::Rebuild(x) => {
            row["element"] = json!(x.element.as_ref().map(|r| reference_text(s, r)));
            row["count"] = json!(x.count);
            row["degree"] = json!(x.degree);
            row["pins"] = json!([format!("{:?}", x.pins[0]), format!("{:?}", x.pins[1])]);
            row["pin_boundary"] = json!(x.pin_boundary);
            row["within"] = json!(x.within);
            row["used_part"] = json!(x.used_part);
            row["result"] = json!(s.result_kind(f.id).map(body_kind_name));
            freeform_reading(s, f.id, &mut row);
        }
        FeatureKind::ControlPoints(x) => {
            row["element"] = json!(x.element.as_ref().map(|r| reference_text(s, r)));
            row["net"] = json!(x.net);
            row["symmetry"] = json!(x.symmetry.as_ref().map(|r| reference_text(s, r)));
            row["half"] = json!(x.half.as_ref().map(|h| json!({
                "plane": reference_text(s, &h.plane),
                "smooth": h.smooth,
            })));
            row["stages"] = json!((x.stages.iter())
                .map(|t| json!({
                    "net": t.net,
                    "edits": t.edits.len(),
                    "raise": t.raise,
                    "knots": t.knots,
                }))
                .collect::<Vec<_>>());
            row["edits"] = json!(x
                .edits
                .iter()
                .map(|e| json!({
                    "index": e.index,
                    "mode": format!("{:?}", e.mode),
                    "law": format!("{:?}", e.law),
                    "radius": e.radius,
                    "distance": num(e.distance),
                    "vector": [num(e.vector[0]), num(e.vector[1]), num(e.vector[2])],
                    "also": e.also.iter().map(|b| json!([b.from, b.to])).collect::<Vec<_>>(),
                    "apart": e.apart,
                    "across": e.across.map(|a| json!({
                        "radius": a.radius,
                        "law": format!("{:?}", a.law),
                    })),
                    "held": e.held,
                    "angle": num(e.angle),
                    "about": format!("{:?}", e.about),
                    "factors": e.factors.map(num),
                    "rounds": e.rounds,
                }))
                .collect::<Vec<_>>());
            row["result"] = json!(s.result_kind(f.id).map(body_kind_name));
        }
        FeatureKind::MatchCurve(x) => {
            row["curve"] = json!(x.curve.as_ref().map(|r| reference_text(s, r)));
            row["end"] = json!(format!("{:?}", x.end));
            row["target"] = json!(x.target.as_ref().map(|r| reference_text(s, r)));
            row["order"] = json!(format!("{:?}", x.order));
            row["keep_other"] = json!(x.keep_other);
            freeform_reading(s, f.id, &mut row);
        }
        FeatureKind::MatchSurface(x) => {
            row["edge"] = json!(x.edge.as_ref().map(|r| reference_text(s, r)));
            row["target"] = json!(x.target.as_ref().map(|r| reference_text(s, r)));
            row["order"] = json!(format!("{:?}", x.order));
            row["keep_opposite"] = json!(x.keep_opposite);
            row["project_ends"] = json!(x.project_ends);
            row["edge2"] = json!(x.edge2.as_ref().map(|r| reference_text(s, r)));
            row["target2"] = json!(x.target2.as_ref().map(|r| reference_text(s, r)));
            row["order2"] = json!(x.order2.map(|o| format!("{o:?}")));
            row["more_sides"] = json!((x.more.iter())
                .map(|m| json!({
                    "edge": m.edge.as_ref().map(|r| reference_text(s, r)),
                    "target": m.target.as_ref().map(|r| reference_text(s, r)),
                    "order": m.order.map(|o| format!("{o:?}")),
                }))
                .collect::<Vec<_>>());
            row["depth"] = json!(x.depth);
            row["tension"] = num(x.tension);
            row["both"] = json!(x.both);
            freeform_reading(s, f.id, &mut row);
        }
        FeatureKind::Implicit(x) => {
            row["generator"] = json!(generator_name(x));
            row["inputs"] = json!(x
                .inputs
                .iter()
                .map(|&f| feature_name(s, f))
                .collect::<Vec<_>>());
            row["params"] = params_object(&x.params);
            row["preview_cell"] = num(x.cell);
            // The expression as the dialog's Expression row reads and
            // takes it (set_field f_gt_graph with text).
            row["graph"] = json!(kangal_commands::graph_text(x));
            implicit_reading(s, f.id, &mut row);
        }
        FeatureKind::MeshConversion(x) => {
            row["source"] = json!(x.source.map(|f| feature_name(s, f)));
            row["tolerance"] = num(x.tolerance);
            row["method"] = json!(format!("{:?}", x.method));
            implicit_reading(s, f.id, &mut row);
        }
        FeatureKind::SolidConversion(x) => {
            row["source"] = json!(x.source.map(|f| feature_name(s, f)));
            row["tolerance"] = num(x.tolerance);
            row["face_budget"] = json!(x.face_budget);
            row["exact"] = json!(x.exact);
            solid_conversion_reading(s, f.id, &mut row);
        }
        _ => return false,
    }
    true
}
