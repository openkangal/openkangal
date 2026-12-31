// SPDX-License-Identifier: AGPL-3.0-or-later
//! The parameters of the curves and surfaces of Surface Design
//! (docs/design/parameters.md §2).

use super::ParamKind::{Angle, Integer, Length, Real};
use super::{d, FieldDesc, ParamKind, Slot};
use crate::doc::FeatureKind;
use crate::surface_fillet::RoundSize;

/// A number in a list of a feature: its path, its kind and the dialog row
/// that edits it.
type Listed<'a> = (String, ParamKind, &'static str, Slot<'a>);

/// The corners of a curve with a radius of their own: `Corner.<n>\\Radius`.
pub(super) fn corner_radii(x: &mut crate::shaping::Corner) -> Vec<Listed<'_>> {
    (x.own.iter_mut())
        .map(|c| {
            let path = format!("Corner.{}\\Radius", c.point + 1);
            (path, Length, "f_gsd_corner_own", Slot::Real(&mut c.radius))
        })
        .collect()
}

/// The tensions of a multi-sections surface where it leaves a support:
/// `Section.<n>\\Tension`.
pub(super) fn section_tensions(x: &mut crate::gsd_surface::GsdMultiSections) -> Vec<Listed<'_>> {
    (x.sections.iter_mut().enumerate())
        .filter(|(_, s)| s.tangent.is_some())
        .map(|(k, s)| {
            let path = format!("Section.{}\\Tension", k + 1);
            (path, Real, "f_gsd_ms_tension", Slot::Real(&mut s.tension))
        })
        .collect()
}

/// What a sweep has at places of its path: `Place.<n>\\Angle` or `Radius`,
/// whichever its type takes.
pub(super) fn sweep_places(x: &mut crate::gsd_surface::GsdSweep) -> Vec<Listed<'_>> {
    let Some(kind) = x.placed_kind() else {
        return Vec::new();
    };
    (x.places.iter_mut().enumerate())
        .map(|(k, p)| {
            let place = format!("Place.{}", k + 1);
            if kind == Angle {
                let slot = Slot::Real(&mut p.angle);
                (
                    format!("{place}\\Angle"),
                    kind,
                    "f_gsd_sweep_place_angle",
                    slot,
                )
            } else {
                let slot = Slot::Real(&mut p.radius);
                (
                    format!("{place}\\Radius"),
                    kind,
                    "f_gsd_sweep_place_radius",
                    slot,
                )
            }
        })
        .collect()
}

/// The boundary curves of a fill with a tension of their own:
/// `Side.<n>\\Tension`, by their place in the boundary.
pub(super) fn side_tensions(x: &mut crate::gsd_surface::GsdFill) -> Vec<Listed<'_>> {
    let boundary = &x.boundary;
    (x.sides.iter_mut())
        .filter_map(|s| {
            let k = boundary.iter().position(|c| *c == s.curve)?;
            let path = format!("Side.{}\\Tension", k + 1);
            let own = Slot::Real(s.tension.as_mut()?);
            Some((path, Real, "f_gsd_fill_side_tension", own))
        })
        .collect()
}

/// The values of a curve from a table that its way uses.
fn table_curve_values(x: &mut crate::table_curve::TableCurve) -> Vec<(FieldDesc, Slot<'_>)> {
    use crate::table_curve::TableWay;
    let r = Slot::Real;
    let [ax, ay, az] = &mut x.at;
    let mut out = vec![
        (d("X", Length, "f_tc_at_x"), r(ax)),
        (d("Y", Length, "f_tc_at_y"), r(ay)),
        (d("Z", Length, "f_tc_at_z"), r(az)),
        (d("Scale", Real, "f_tc_scale"), r(&mut x.scale)),
        (d("Angle", Angle, "f_tc_angle"), r(&mut x.angle)),
    ];
    if x.way == TableWay::Smoothed {
        let field = d("Tolerance", Length, "f_tc_tolerance");
        out.push((field, r(&mut x.tolerance)));
    }
    if let Some(angle) = &mut x.corner_angle {
        out.push((d("CornerAngle", Angle, "f_tc_corner_angle"), r(angle)));
    }
    if let Some(cam) = &mut x.cam {
        out.push((d("BaseRadius", Length, "f_cam_base"), r(&mut cam.base)));
        if let Some(radius) = &mut cam.roller {
            out.push((d("RollerRadius", Length, "f_cam_roller"), r(radius)));
            out.push((d("Beside", Length, "f_cam_beside"), r(&mut cam.beside)));
        }
    }
    out
}

/// The values of a form finding that its kind uses.
fn form_values(x: &mut crate::form_finding::FormFinding) -> Vec<(FieldDesc, Slot<'_>)> {
    use crate::form_finding::FormKind;
    let r = Slot::Real;
    let (kind, free) = (x.kind, x.has_free_edges());
    let cells = (
        d("Cells", Integer, "f_form_cells"),
        Slot::Count(&mut x.cells),
    );
    if !kind.is_tight() {
        return vec![(d("Rise", Length, "f_form_rise"), r(&mut x.rise)), cells];
    }
    let mut rows = vec![(d("Tension", Real, "f_form_tension"), r(&mut x.tension))];
    if kind == FormKind::Membrane {
        rows.push((d("CrossTension", Real, "f_form_across"), r(&mut x.across)));
    }
    rows.push((d("Pressure", Real, "f_form_pressure"), r(&mut x.pressure)));
    if free {
        rows.push((d("Cable", Real, "f_form_cable"), r(&mut x.cable)));
    }
    rows.push(cells);
    rows
}

/// The values of a kept analysis that its kind uses.
fn check_values(x: &mut crate::surface_check::SurfaceCheck) -> Vec<(FieldDesc, Slot<'_>)> {
    use crate::surface_check::CheckKind;
    let r = Slot::Real;
    match x.kind {
        CheckKind::Draft => vec![(d("Limit", Angle, "f_an_draft_limit"), r(&mut x.limit))],
        CheckKind::Curvature => vec![
            (d("Radius", Length, "f_an_radius_limit"), r(&mut x.radius)),
            (d("Low", Real, "f_an_range_low"), r(&mut x.low)),
            (d("High", Real, "f_an_range_high"), r(&mut x.high)),
            (
                d("CombScale", Real, "f_an_comb_scale"),
                r(&mut x.comb_scale),
            ),
            (
                d("CombDensity", Integer, "f_an_comb_density"),
                Slot::Count(&mut x.comb_density),
            ),
        ],
        CheckKind::Connect => vec![
            (d("MaximumGap", Length, "f_an_max_gap"), r(&mut x.max_gap)),
            (
                d("FromDistance", Length, "f_an_from_distance"),
                r(&mut x.from_distance),
            ),
            (
                d("FromAngle", Angle, "f_an_from_angle"),
                r(&mut x.from_angle),
            ),
            (d("FromJump", Real, "f_an_from_jump"), r(&mut x.from_jump)),
            (
                d("LimitDistance", Length, "f_an_limit_distance"),
                r(&mut x.limit_distance),
            ),
            (
                d("LimitAngle", Angle, "f_an_limit_angle"),
                r(&mut x.limit_angle),
            ),
            (
                d("LimitJump", Real, "f_an_limit_jump"),
                r(&mut x.limit_jump),
            ),
        ],
        CheckKind::Distance => {
            let x = &mut x.skin;
            vec![
                (d("Allowed", Length, "f_sk_allowed"), r(&mut x.allowed)),
                (d("Reach", Length, "f_sk_reach"), r(&mut x.reach)),
                (d("SpikeScale", Real, "f_sk_spikes"), r(&mut x.spike_scale)),
            ]
        }
        CheckKind::Light => {
            let x = &mut x.skin;
            if x.light == crate::skin_check::LightKind::Isophotes {
                let step = d("StepAngle", Angle, "f_sk_step_angle");
                return vec![(step, r(&mut x.step_angle))];
            }
            vec![
                (d("Spacing", Length, "f_sk_spacing"), r(&mut x.spacing)),
                (d("Count", Integer, "f_sk_count"), Slot::Count(&mut x.count)),
            ]
        }
        CheckKind::Cuts => {
            let teeth = (
                d("CombDensity", Integer, "f_an_comb_density"),
                Slot::Count(&mut x.comb_density),
            );
            let x = &mut x.skin;
            vec![
                (d("Spacing", Length, "f_sk_spacing"), r(&mut x.spacing)),
                (d("Count", Integer, "f_sk_count"), Slot::Count(&mut x.count)),
                (d("Offset", Length, "f_sk_offset"), r(&mut x.offset)),
                (
                    d("BendScale", Real, "f_sk_bend_scale"),
                    r(&mut x.bend_scale),
                ),
                teeth,
            ]
        }
        CheckKind::Heights => {
            let spacing = d("Spacing", Length, "f_sk_spacing");
            vec![(spacing, r(&mut x.skin.spacing))]
        }
        CheckKind::List => Vec::new(),
    }
}

/// The offsets of a Thick Surface's faces that have their own:
/// `Face.<n>\\First` and `Face.<n>\\Second`, in the order they were picked.
pub(super) fn face_offsets(x: &mut crate::cutting::ThickSurface) -> Vec<Listed<'_>> {
    (x.others.iter_mut().enumerate())
        .flat_map(|(k, o)| {
            let of = |what: &str| format!("Face.{}\\{what}", k + 1);
            [
                (
                    of("First"),
                    Length,
                    "f_pd_thick_surface_other_first",
                    Slot::Real(&mut o.first),
                ),
                (
                    of("Second"),
                    Length,
                    "f_pd_thick_surface_other_second",
                    Slot::Real(&mut o.second),
                ),
            ]
        })
        .collect()
}

/// The points of a spline with a shape of their own:
/// `Shape.<n>\\Tension` and, where one is given, `Shape.<n>\\Radius`.
pub(super) fn spline_shapes(shapes: &mut [crate::spline_shape::PointShape]) -> Vec<Listed<'_>> {
    (shapes.iter_mut())
        .flat_map(|s| {
            let of = |what: &str| format!("Shape.{}\\{what}", s.point + 1);
            let (tension, radius) = (of("Tension"), of("Radius"));
            let tension = (
                tension,
                Real,
                "f_spline_tension",
                Slot::Real(&mut s.tension),
            );
            let radius =
                (s.radius.as_mut()).map(|r| (radius, Length, "f_spline_radius", Slot::Real(r)));
            std::iter::once(tension).chain(radius)
        })
        .collect()
}

/// The parts of a Helix: `Part.<n>\\Turns`, `Pitch` and `EndPitch`.
pub(super) fn helix_parts(x: &mut crate::gsd_curve::GsdHelix) -> Vec<Listed<'_>> {
    (x.coils.iter_mut().enumerate())
        .flat_map(|(k, p)| {
            let of = |what: &str| format!("Part.{}\\{what}", k + 1);
            let real = Slot::Real;
            [
                (of("Turns"), Real, "f_helix_turns", real(&mut p.turns)),
                (
                    of("Pitch"),
                    Length,
                    "f_helix_part_pitch",
                    real(&mut p.pitch),
                ),
                (
                    of("EndPitch"),
                    Length,
                    "f_helix_part_end_pitch",
                    real(&mut p.pitch_end),
                ),
            ]
        })
        .collect()
}

/// The parameters of a curve or surface feature that has any.
pub(super) fn slots(kind: &mut FeatureKind) -> Vec<(FieldDesc, Slot<'_>)> {
    let r = Slot::Real;
    match kind {
        FeatureKind::SurfaceExtrude(x) => vec![
            (
                d("FirstLimit\\Length", Length, "f_gsd_limit1"),
                r(&mut x.first),
            ),
            (
                d("SecondLimit\\Length", Length, "f_gsd_limit2"),
                r(&mut x.second),
            ),
        ],
        FeatureKind::SurfaceRevolve(v) => vec![
            (
                d("FirstAngle", Angle, "f_first_angle"),
                r(&mut v.revolution.first),
            ),
            (
                d("SecondAngle", Angle, "f_second_angle"),
                r(&mut v.revolution.second),
            ),
        ],
        FeatureKind::Circle(x) => vec![
            (d("Radius", Length, "f_gsd_radius"), r(&mut x.radius)),
            (d("StartAngle", Angle, "f_gsd_start"), r(&mut x.start)),
            (d("EndAngle", Angle, "f_gsd_end"), r(&mut x.end)),
        ],
        FeatureKind::Polyline(x) => vec![(d("Radius", Length, "f_gsd_radius"), r(&mut x.radius))],
        FeatureKind::Parallel(x) => vec![(d("Offset", Length, "f_gsd_offset"), r(&mut x.distance))],
        FeatureKind::Sweep(x) => vec![
            (d("Radius", Length, "f_gsd_radius"), r(&mut x.radius)),
            (d("Angle", Angle, "f_gsd_sweep_angle"), r(&mut x.angle)),
            (
                d("EndAngle", Angle, "f_gsd_sweep_angle_end"),
                r(&mut x.angle_end),
            ),
            (d("Length1", Length, "f_gsd_length1"), r(&mut x.length1)),
            (d("Length2", Length, "f_gsd_length2"), r(&mut x.length2)),
            (d("DraftAngle", Angle, "f_gsd_draft_angle"), r(&mut x.draft)),
            (
                d("Parameter", Real, "f_gsd_sweep_parameter"),
                r(&mut x.parameter),
            ),
            (d("Scale", Real, "f_gsd_sweep_scale"), r(&mut x.carry.scale)),
            (
                d("EndScale", Real, "f_gsd_sweep_scale_end"),
                r(&mut x.carry.scale_end),
            ),
            (
                d("Deviation", Length, "f_gsd_path_smooth"),
                r(&mut x.smooth),
            ),
            (
                d("EndDraftAngle", Angle, "f_gsd_draft_angle_end"),
                r(&mut x.draft_end),
            ),
            (d("Lighter", Length, "f_gsd_lighter"), r(&mut x.lighter)),
        ],
        FeatureKind::MultiSectionsSurface(x) => vec![
            (
                d("Deviation", Length, "f_gsd_path_smooth"),
                r(&mut x.smooth),
            ),
            (d("Lighter", Length, "f_gsd_lighter"), r(&mut x.lighter)),
        ],
        FeatureKind::Fill(x) => {
            let mut rows = vec![(d("Tension", Real, "f_gsd_fill_tension"), r(&mut x.tension))];
            if let Some(net) = &mut x.light {
                let ([cu, cv], [du, dv]) = (&mut net.count, &mut net.degree);
                let c = Slot::Count;
                rows.extend([
                    (d("Count\\U", Integer, "f_gsd_fill_count_u"), c(cu)),
                    (d("Count\\V", Integer, "f_gsd_fill_count_v"), c(cv)),
                    (d("Degree\\U", Integer, "f_gsd_fill_degree_u"), c(du)),
                    (d("Degree\\V", Integer, "f_gsd_fill_degree_v"), c(dv)),
                ]);
            }
            rows
        }
        FeatureKind::Network(x) => vec![(
            d("Tolerance", Length, "f_network_tolerance"),
            r(&mut x.tolerance),
        )],
        FeatureKind::Sphere(x) => vec![
            (d("Radius", Length, "f_gsd_radius"), r(&mut x.radius)),
            (
                d("ParallelStartAngle", Angle, "f_gsd_parallel_start"),
                r(&mut x.parallel_start),
            ),
            (
                d("ParallelEndAngle", Angle, "f_gsd_parallel_end"),
                r(&mut x.parallel_end),
            ),
            (
                d("MeridianStartAngle", Angle, "f_gsd_meridian_start"),
                r(&mut x.meridian_start),
            ),
            (
                d("MeridianEndAngle", Angle, "f_gsd_meridian_end"),
                r(&mut x.meridian_end),
            ),
        ],
        FeatureKind::Helix(x) => {
            let mut out = vec![
                (d("Pitch", Length, "f_gsd_pitch"), r(&mut x.pitch)),
                (d("Height", Length, "f_gsd_height"), r(&mut x.height)),
                (
                    d("StartingAngle", Angle, "f_gsd_starting_angle"),
                    r(&mut x.start_angle),
                ),
                (d("TaperAngle", Angle, "f_gsd_taper"), r(&mut x.taper)),
                (
                    d("Revolutions", Real, "f_gsd_revolutions"),
                    r(&mut x.revolutions),
                ),
            ];
            // The S law's end pitch, only when the helix has one.
            if let Some(end) = x.end_pitch.as_mut() {
                out.push((d("EndPitch", Length, "f_gsd_end_pitch"), r(end)));
            }
            out
        }
        FeatureKind::Cylinder(x) => vec![
            (d("Radius", Length, "f_gsd_radius"), r(&mut x.radius)),
            (d("Length1", Length, "f_gsd_length1"), r(&mut x.first)),
            (d("Length2", Length, "f_gsd_length2"), r(&mut x.second)),
        ],
        FeatureKind::Join(x) => vec![
            (
                d("MergingDistance", Length, "f_gsd_merge"),
                r(&mut x.distance),
            ),
            (d("TangencyAngle", Angle, "f_join_angle"), r(&mut x.angle)),
        ],
        FeatureKind::Healing(x) => vec![
            (
                d("MergingDistance", Length, "f_gsd_merge"),
                r(&mut x.distance),
            ),
            (
                d("DistanceObjective", Length, "f_gsd_heal_distance"),
                r(&mut x.distance_objective),
            ),
            (
                d("TangencyAngle", Angle, "f_gsd_heal_angle"),
                r(&mut x.tangency_angle),
            ),
            (
                d("TangencyObjective", Angle, "f_gsd_heal_objective"),
                r(&mut x.tangency_objective),
            ),
        ],
        FeatureKind::Moved(x) => match &mut x.motion {
            crate::operations::Motion::Translation(t) => vec![
                (d("Distance", Length, "f_tr_distance"), r(&mut t.distance)),
                (d("X", Length, "f_tr_x"), r(&mut t.vector.x)),
                (d("Y", Length, "f_tr_y"), r(&mut t.vector.y)),
                (d("Z", Length, "f_tr_z"), r(&mut t.vector.z)),
            ],
            crate::operations::Motion::Rotation(t) => {
                vec![(d("Angle", Angle, "f_rot_angle"), r(&mut t.angle))]
            }
            crate::operations::Motion::Scaling(t) => {
                vec![(d("Ratio", Real, "f_scale_ratio"), r(&mut t.ratio))]
            }
            crate::operations::Motion::Symmetry(_) => Vec::new(),
        },
        FeatureKind::ThickSurface(x) => vec![
            (
                d("First", Length, "f_pd_thick_surface_first"),
                r(&mut x.first),
            ),
            (
                d("Second", Length, "f_pd_thick_surface_second"),
                r(&mut x.second),
            ),
        ],
        FeatureKind::SurfaceOffset(x) => {
            let end = x.along.iter_mut().map(|l| &mut l.end);
            let end = end.map(|e| (d("EndOffset", Length, "f_offset_end"), r(e)));
            let mut out = vec![
                (d("Offset", Length, "f_offset_distance"), r(&mut x.distance)),
                (
                    d("Deviation", Length, "f_offset_deviation"),
                    r(&mut x.deviation),
                ),
            ];
            out.extend(end);
            out
        }
        FeatureKind::Extrapolate(x) => vec![(
            d("Length", Length, "f_extrapolate_length"),
            r(&mut x.length),
        )],
        FeatureKind::Blend(x) => vec![
            (
                d("FirstTension", Real, "f_blend_tension1"),
                r(&mut x.first.tension),
            ),
            (
                d("SecondTension", Real, "f_blend_tension2"),
                r(&mut x.second.tension),
            ),
            (
                d("FirstEndTension", Real, "f_blend_end_tension1"),
                r(&mut x.first.tension_end),
            ),
            (
                d("SecondEndTension", Real, "f_blend_end_tension2"),
                r(&mut x.second.tension_end),
            ),
            (
                d("FirstBulge", Real, "f_blend_bulge1"),
                r(&mut x.first.bulge),
            ),
            (
                d("SecondBulge", Real, "f_blend_bulge2"),
                r(&mut x.second.bulge),
            ),
        ],
        FeatureKind::CurveSmooth(x) => vec![(
            d("Deviation", Length, "f_smooth_deviation"),
            r(&mut x.deviation),
        )],
        FeatureKind::TableCurve(x) => table_curve_values(x),
        FeatureKind::FormFinding(x) => form_values(x),
        FeatureKind::SurfaceCheck(x) => check_values(x),
        FeatureKind::Law(x) => (x.curves.iter_mut())
            .map(|c| (d("Scaling", Real, "f_law_scale"), r(&mut c.scale)))
            .collect(),
        FeatureKind::Projection(x) => vec![(
            d("Deviation", Length, "f_gsd_project_smooth"),
            r(&mut x.smooth),
        )],
        FeatureKind::Extract(x) => vec![(
            d("TangencyAngle", Angle, "f_extract_angle"),
            r(&mut x.angle),
        )],
        FeatureKind::SurfaceFillet(x) => {
            let mut rows = vec![
                (d("Radius", Length, "f_sfillet_radius"), r(&mut x.radius)),
                (d("Parameter", Real, "f_sfillet_conic"), r(&mut x.conic)),
                (d("Tension", Real, "f_sfillet_tension"), r(&mut x.tension)),
            ];
            match x.size {
                RoundSize::TwoRadii => rows.push((
                    d("EndRadius", Length, "f_sfillet_end_radius"),
                    r(&mut x.end_radius),
                )),
                RoundSize::Width => {
                    rows.push((d("Width", Length, "f_sfillet_width"), r(&mut x.width)));
                }
                RoundSize::Radius | RoundSize::HoldCurve => {}
            }
            rows
        }
        FeatureKind::SkinFillet(x) => super::fillet::edge_fillet(&mut x.fillet),
        FeatureKind::CurveOffset3D(x) => vec![(
            d("Offset", Length, "f_curve_offset_distance"),
            r(&mut x.distance),
        )],
        FeatureKind::ReflectLine(x) => {
            vec![(d("Angle", Angle, "f_reflect_angle"), r(&mut x.angle))]
        }
        FeatureKind::Spiral(x) => vec![
            (
                d("StartRadius", Length, "f_spiral_start_radius"),
                r(&mut x.start_radius),
            ),
            (
                d("EndRadius", Length, "f_spiral_end_radius"),
                r(&mut x.end_radius),
            ),
            (
                d("Revolutions", Real, "f_spiral_revolutions"),
                r(&mut x.revolutions),
            ),
            (
                d("EndAngle", Angle, "f_spiral_end_angle"),
                r(&mut x.end_angle),
            ),
            (d("Pitch", Length, "f_spiral_pitch"), r(&mut x.pitch)),
        ],
        _ => Vec::new(),
    }
}
