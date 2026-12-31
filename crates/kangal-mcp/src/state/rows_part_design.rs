// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tree row fields of the solid features of Part Design.

use super::*;

/// An object of a dress-up: an edge or face by name, or what it asks for.
fn object_text(s: &Session, me: FeatureId, o: &kangal_core::doc::ChamferObject) -> String {
    match (o.sub_name(), o.features().as_slice()) {
        (Some(name), _) => sub_text(s, me, &name),
        (None, [a, b]) => format!("Between({}, {})", feature_name(s, *a), feature_name(s, *b)),
        (None, _) => String::new(),
    }
}

pub(super) fn part_design_row(s: &Session, f: &kangal_core::doc::Feature, row: &mut Value) -> bool {
    let id = f.id;
    match &f.kind {
        FeatureKind::Pad(p) | FeatureKind::Pocket(p) => {
            row["profile"] = json!(feature_name(s, p.sketch));
            if p.first.kind == LimitType::Dimension {
                row["length"] = num(p.first.length);
            }
            row["first_limit"] = limit_json(s, &p.first);
            row["second_limit"] = limit_json(s, &p.second_limit());
            row["reversed"] = json!(p.reversed);
            row["mirrored"] = json!(p.mirrored);
            part_options::profile(s, &p.profile, row);
            part_options::thin(&p.thin, row);
            if let Some(draft) = p.draft {
                row["draft"] = num(draft.to_degrees());
            }
            part_options::ends(s, &p.ends, row);
        }
        FeatureKind::Shaft(r) | FeatureKind::Groove(r) => {
            row["profile"] = json!(feature_name(s, r.sketch));
            row["axis"] = json!(revolution_axis_name(s, r));
            row["first_angle"] = num(r.first.to_degrees());
            row["second_angle"] = num(r.second.to_degrees());
            part_options::turn_stops(s, r, row);
            row["reversed"] = json!(r.reversed);
            if r.reverse_side {
                row["reverse_side"] = json!(true);
            }
            part_options::profile(s, &r.profile, row);
            part_options::thin(&r.thin, row);
        }
        FeatureKind::Chamfer(c) => {
            row["objects"] = json!(c
                .objects
                .iter()
                .map(|o| object_text(s, f.id, o))
                .collect::<Vec<_>>());
            row["mode"] = json!(format!("{:?}", c.mode));
            row["length1"] = num(c.length1);
            row["angle"] = num(c.angle.to_degrees());
            row["length2"] = num(c.length2);
            row["reversed"] = json!(c.reversed);
            row["propagation"] = json!(format!("{:?}", c.propagation));
            super::rows_fillet::limits(s, row, &c.limits);
            if let Some(hold) = c.hold {
                row["on_a_narrow_face_keeps"] = json!(format!("{hold:?}"));
            }
        }
        FeatureKind::EdgeFillet(e) => {
            row["objects"] = json!(e
                .objects
                .iter()
                .map(|o| object_text(s, f.id, o))
                .collect::<Vec<_>>());
            row["radius"] = num(e.radius);
            row["propagation"] = json!(match e.propagation {
                kangal_core::doc::Propagation::Tangency => "Tangency",
                kangal_core::doc::Propagation::Minimal => "Minimal",
            });
            super::rows_fillet::options(s, f.id, row, &e.options);
            // A Variable Radius Fillet: its points and law.
            if let Some(v) = &e.variable {
                row["variation"] = json!(if v.variation.is_cubic() {
                    "Cubic"
                } else {
                    "Linear"
                });
                row["points"] = json!(v
                    .points
                    .iter()
                    .map(|p| json!({
                        "vertex": sub_text(
                            s,
                            f.id,
                            &kangal_core::naming::SubName::Vertex(p.vertex.clone())
                        ),
                        "radius": num(p.radius),
                    }))
                    .collect::<Vec<_>>());
            }
        }
        FeatureKind::Shell(sh) => {
            let face = |name: &kangal_core::naming::FaceName| {
                sub_text(s, f.id, &kangal_core::naming::SubName::Face(*name))
            };
            row["inside"] = num(sh.inside);
            row["outside"] = num(sh.outside);
            row["removed"] = json!(sh.removed.iter().map(face).collect::<Vec<_>>());
            row["others"] = json!(sh
                .others
                .iter()
                .map(|o| json!({ "face": face(&o.face), "thickness": num(o.thickness) }))
                .collect::<Vec<_>>());
        }
        FeatureKind::Thickness(t) => {
            let face = |name: &kangal_core::naming::FaceName| {
                sub_text(s, f.id, &kangal_core::naming::SubName::Face(*name))
            };
            row["thickness"] = num(t.thickness);
            if !t.ignored.is_empty() {
                row["ignored"] = json!(t.ignored.iter().map(face).collect::<Vec<_>>());
            }
            row["faces"] = json!(t.faces.iter().map(face).collect::<Vec<_>>());
            row["others"] = json!(t
                .others
                .iter()
                .map(|o| json!({ "face": face(&o.face), "thickness": num(o.thickness) }))
                .collect::<Vec<_>>());
        }
        FeatureKind::DraftAngle(x) => {
            row["angle"] = num(x.angle.to_degrees());
            row["faces"] = json!(x
                .faces
                .iter()
                .map(|n| sub_text(s, f.id, &SubName::Face(*n)))
                .collect::<Vec<_>>());
            if x.from_round {
                row["from_round"] = json!(true);
            }
            if !x.points.is_empty() {
                let points = x.points.iter();
                row["point_angles"] = points.map(|p| num(p.angle.to_degrees())).collect();
            }
            row["neutral"] = json!(x.neutral.as_ref().map(|r| reference_text(s, r)));
            row["pulling"] = json!(x.pulling.as_ref().map(|r| reference_text(s, r)));
            row["parting"] = json!(x.parting.as_ref().map(|r| reference_text(s, r)));
            row["by_neutral"] = json!(x.by_neutral);
            row["all_walls"] = json!(x.all_walls);
            row["propagation"] = json!(if x.propagation { "smooth" } else { "none" });
            row["reverse"] = json!(x.reverse);
            row["parting_is_neutral"] = json!(x.parting_is_neutral);
            row["both_sides"] = json!(x.both_sides);
            if let Some(other) = x.other_angle.filter(|_| x.both_sides) {
                row["other_angle"] = num(other.to_degrees());
            }
            let limits = [
                (&x.limit, x.limit_reversed),
                (&x.second_limit, x.second_limit_reversed),
            ];
            let limits: Vec<_> = limits
                .iter()
                .filter_map(|(r, reversed)| {
                    let element = reference_text(s, r.as_ref()?);
                    Some(json!({ "element": element, "reversed": reversed }))
                })
                .collect();
            if !limits.is_empty() {
                row["limits"] = json!(limits);
            }
        }
        FeatureKind::Stiffener(x) => {
            row["thickness1"] = num(x.thickness1);
            row["thickness2"] = num(x.thickness2);
            if !x.mould.is_plain() {
                let m = &x.mould;
                row["lean_deg"] = num(m.lean.to_degrees());
                row["held_at_foot"] = json!(m.held == kangal_core::doc::HeldAt::Foot);
                row["foot_radius"] = num(m.foot);
                row["round_all_around"] = json!(m.around);
                row["top_radius"] = num(m.top);
            }
        }
        FeatureKind::ThreadTap(x) => {
            // `depth` is the tree nesting, as on every row (T14-b):
            // the stored Thread Depth is `thread_depth`.
            row["diameter"] = num(x.diameter);
            row["thread_depth"] = num(x.depth);
            row["pitch"] = num(x.pitch);
            row["lateral"] = json!(x.lateral.as_ref().map(|r| reference_text(s, r)));
            if !x.more.is_empty() {
                let more = x.more.iter().map(|r| reference_text(s, r));
                row["more_faces"] = json!(more.collect::<Vec<_>>());
            }
            row["limit"] = json!(x.limit.as_ref().map(|r| reference_text(s, r)));
            row["bottom_limit"] = json!(x.bottom_limit.as_ref().map(|r| reference_text(s, r)));
            row["reversed"] = json!(x.reversed);
            row["hand"] = json!(if x.left_handed { "left" } else { "right" });
            row["standard"] = json!(format!("{:?}", x.standard));
            row["bottom"] = json!(format!("{:?}", x.bottom));
            // Where the update put it (the solid does not change).
            if let Some(t) = s.cx.build.thread(id) {
                row["type"] = json!(if t.tap { "tap" } else { "thread" });
                row["size"] = json!(t.size);
                row["support_diameter"] = num(t.support_diameter);
                row["support_height"] = num(t.support_height);
                // The length it has after the bottom type.
                row["threaded_length"] = num(t.depth);
                row["start"] = json!([num(t.origin.x), num(t.origin.y), num(t.origin.z)]);
                row["direction"] =
                    json!([num(t.direction.x), num(t.direction.y), num(t.direction.z)]);
            }
            // The copies patterns carried with its hole or shaft.
            row["copies"] = json!(s
                .cx
                .build
                .copies_of_thread(id)
                .map(|c| thread_copy_json(s, c))
                .collect::<Vec<_>>());
        }
        FeatureKind::Rib(x) | FeatureKind::Slot(x) => {
            row["sketch"] = json!(feature_name(s, x.sketch));
            row["center"] = json!(x.center.as_ref().map(|r| reference_text(s, r)));
            row["control"] = json!(format!("{:?}", x.control));
            row["reference"] = json!(x.reference.as_ref().map(|r| reference_text(s, r)));
            row["move_profile"] = json!(x.move_profile);
            row["merge_ends"] = json!(x.merge_ends);
            row["thick"] = json!(x.thick);
            row["thickness1"] = num(x.thickness1);
            row["thickness2"] = num(x.thickness2);
            row["neutral"] = json!(x.neutral);
            if x.twist != 0.0 {
                row["twist"] = num(x.twist.to_degrees());
            }
            part_options::profile(s, &x.profile, row);
            part_options::sweep(s, &x.more, row);
        }
        FeatureKind::MultiSections(x) | FeatureKind::RemovedMultiSections(x) => {
            row["sections"] = json!(x
                .sections
                .iter()
                .map(|m| json!({
                    "profile": reference_text(s, &m.profile),
                    "closing": m.closing,
                    "reversed": m.reversed,
                    "tangent": m.tangent.as_ref().map(|r| reference_text(s, r)),
                }))
                .collect::<Vec<_>>());
            row["coupling"] = json!(format!("{:?}", x.coupling));
            row["guides"] = json!(x
                .guides
                .iter()
                .map(|r| reference_text(s, r))
                .collect::<Vec<_>>());
            row["spine"] = json!(x.spine.as_ref().map(|r| reference_text(s, r)));
            row["relimit_start"] = json!(x.relimit_start);
            row["relimit_end"] = json!(x.relimit_end);
            row["smooth_angular"] = json!(x.smooth_angular);
            row["angular_correction"] = num(x.angular_correction.to_degrees());
            row["smooth_deviation"] = json!(x.smooth_deviation);
            row["deviation"] = num(x.deviation);
        }
        _ => return false,
    }
    true
}
