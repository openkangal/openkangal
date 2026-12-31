// SPDX-License-Identifier: AGPL-3.0-or-later
//! The feature parameters (docs/design/parameters.md §2): every length,
//! angle and count a feature definition stores, by its stable path
//! (`FirstLimit\Length`), with its kind and the dialog row that edits it.
//!
//! This table is the one place that knows which field of which feature is a
//! parameter: relations read and write fields through it, the dialogs map
//! their rows to paths through it, MCP reports through it. A test checks
//! that every number a feature writes to the file is in it.

mod bladed_wheel;
mod cable_bundle;
mod fillet;
mod frame;
mod hole;
mod keys;
mod lens;
mod mould_holes;
mod rib;
mod shaping;
mod sheet_metal;
mod standard_part;
mod surfaces;
mod volute;

use super::ParamKind;
use crate::doc::{FeatureKind, MoveWay, OtherThickness};
use crate::reference::{AxisSystemDef, LineDef, PlaneDef, PointDef};
use crate::sketch::{ConstraintId, ConstraintKind, Sketch};

mod part_options;
pub use standard_part::input_key as standard_input_key;

/// One parameter of a feature kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FieldDesc {
    /// The path below the feature (`FirstLimit\Length`).
    pub path: &'static str,
    pub kind: ParamKind,
    /// The key of the dialog row that edits it (`f_length`).
    pub key: &'static str,
}

const fn d(path: &'static str, kind: ParamKind, key: &'static str) -> FieldDesc {
    FieldDesc { path, kind, key }
}

/// Where a parameter's value lives.
enum Slot<'a> {
    Real(&'a mut f64),
    Count(&'a mut u32),
    /// The size of a standard part by its number, only read here: other
    /// values change with it ([`standard_part::resize`]).
    Size(f64),
}

impl Slot<'_> {
    fn get(&self) -> f64 {
        match self {
            Slot::Real(v) => **v,
            Slot::Count(n) => f64::from(**n),
            Slot::Size(number) => *number,
        }
    }

    fn set(&mut self, v: f64) {
        match self {
            Slot::Real(x) => **x = v,
            Slot::Count(n) => **n = v.round().clamp(0.0, f64::from(u32::MAX)) as u32,
            Slot::Size(_) => {}
        }
    }
}

use ParamKind::{Angle, Integer, Length, Real};

/// The parameters of a feature with their places, for every kind but the
/// sketch (whose dimensions are listed by [`dimension_params`]).
fn slots(kind: &mut FeatureKind) -> Vec<(FieldDesc, Slot<'_>)> {
    let r = Slot::Real;
    let c = Slot::Count;
    match kind {
        FeatureKind::Pad(e) | FeatureKind::Pocket(e) => vec![
            (
                d("FirstLimit\\Length", Length, "f_length"),
                r(&mut e.first.length),
            ),
            (
                d("FirstLimit\\Offset", Length, "f_offset"),
                r(&mut e.first.offset),
            ),
            (
                d("SecondLimit\\Length", Length, "f_length2"),
                r(&mut e.second.length),
            ),
            (
                d("SecondLimit\\Offset", Length, "f_offset2"),
                r(&mut e.second.offset),
            ),
        ]
        .into_iter()
        .chain(part_options::extrusion(
            &mut e.thin,
            &mut e.draft,
            &mut e.ends.begin,
        ))
        .collect(),
        FeatureKind::SurfaceExtrude(_)
        | FeatureKind::SurfaceRevolve(_)
        | FeatureKind::Circle(_)
        | FeatureKind::Polyline(_)
        | FeatureKind::Parallel(_)
        | FeatureKind::Sweep(_)
        | FeatureKind::MultiSectionsSurface(_)
        | FeatureKind::Fill(_)
        | FeatureKind::Network(_)
        | FeatureKind::Sphere(_)
        | FeatureKind::Helix(_)
        | FeatureKind::Cylinder(_)
        | FeatureKind::Join(_)
        | FeatureKind::Healing(_)
        | FeatureKind::Moved(_)
        | FeatureKind::ThickSurface(_)
        | FeatureKind::SurfaceOffset(_)
        | FeatureKind::Extrapolate(_)
        | FeatureKind::Blend(_)
        | FeatureKind::SurfaceFillet(_)
        | FeatureKind::SkinFillet(_)
        | FeatureKind::CurveSmooth(_)
        | FeatureKind::TableCurve(_)
        | FeatureKind::FormFinding(_)
        | FeatureKind::Projection(_)
        | FeatureKind::Extract(_)
        | FeatureKind::Law(_)
        | FeatureKind::SurfaceCheck(_)
        | FeatureKind::CurveOffset3D(_)
        | FeatureKind::ReflectLine(_)
        | FeatureKind::Spiral(_) => surfaces::slots(kind),
        // The width of the cut, while every piece is kept.
        FeatureKind::Split(x) => match x.all {
            true => vec![(d("Gap", Length, "f_pd_split_gap"), r(&mut x.gap))],
            false => Vec::new(),
        },
        FeatureKind::Shaft(v) | FeatureKind::Groove(v) => {
            let mut rows = vec![
                (d("FirstAngle", Angle, "f_first_angle"), r(&mut v.first)),
                (d("SecondAngle", Angle, "f_second_angle"), r(&mut v.second)),
            ];
            // Thick Profile's thicknesses, while it is on.
            if let Some(t) = &mut v.thin {
                rows.push((
                    d("Thickness1", Length, "f_revolve_thickness1"),
                    r(&mut t.thickness1),
                ));
                rows.push((
                    d("Thickness2", Length, "f_revolve_thickness2"),
                    r(&mut t.thickness2),
                ));
            }
            rows
        }
        FeatureKind::Chamfer(ch) => vec![
            (
                d("Length1", Length, "f_chamfer_length1"),
                r(&mut ch.length1),
            ),
            (d("Angle", Angle, "f_chamfer_angle"), r(&mut ch.angle)),
            (
                d("Length2", Length, "f_chamfer_length2"),
                r(&mut ch.length2),
            ),
        ],
        FeatureKind::EdgeFillet(f) => fillet::edge_fillet(f),
        // The other-thickness faces are numbered parameters
        // (`OtherThickness.<n>`, [`other_params`]).
        FeatureKind::Shell(s) => vec![
            (
                d("InsideThickness", Length, "f_shell_inside"),
                r(&mut s.inside),
            ),
            (
                d("OutsideThickness", Length, "f_shell_outside"),
                r(&mut s.outside),
            ),
        ],
        FeatureKind::Thickness(t) => vec![(
            d("Thickness", Length, "f_thickness_value"),
            r(&mut t.thickness),
        )],
        FeatureKind::DraftAngle(x) => {
            let mut rows = vec![(d("Angle", Angle, "f_draft_angle_angle"), r(&mut x.angle))];
            if let Some(other) = x.other_angle.as_mut().filter(|_| x.both_sides) {
                rows.push((d("OtherAngle", Angle, "f_draft_angle_other_angle"), r(other)));
            }
            rows
        }
        FeatureKind::Stiffener(x) => vec![
            (
                d("Thickness1", Length, "f_stiffener_thickness1"),
                r(&mut x.thickness1),
            ),
            (
                d("Thickness2", Length, "f_stiffener_thickness2"),
                r(&mut x.thickness2),
            ),
            (
                d("Lean", Angle, "f_stiffener_lean"),
                r(&mut x.mould.lean),
            ),
            (
                d("FootRadius", Length, "f_stiffener_foot"),
                r(&mut x.mould.foot),
            ),
            (
                d("TopRadius", Length, "f_stiffener_top"),
                r(&mut x.mould.top),
            ),
        ],
        FeatureKind::ThreadTap(x) => vec![
            (
                d("Diameter", Length, "f_thread_tap_diameter"),
                r(&mut x.diameter),
            ),
            (d("Depth", Length, "f_thread_tap_depth"), r(&mut x.depth)),
            (d("Pitch", Length, "f_thread_tap_pitch"), r(&mut x.pitch)),
        ],
        FeatureKind::Rib(x) => rib::rows(x, false),
        FeatureKind::Slot(x) => rib::rows(x, true),
        FeatureKind::MultiSections(x) | FeatureKind::RemovedMultiSections(x) => vec![
            (
                d("Deviation", Length, "f_ms_deviation"),
                r(&mut x.deviation),
            ),
            (
                d("AngularCorrection", Angle, "f_ms_angular_correction"),
                r(&mut x.angular_correction),
            ),
        ],
        // A conic's, only when it has one of its own.
        FeatureKind::Spline(x) => (x.parameter.iter_mut())
            .map(|p| (d("Parameter", Real, "f_spline_parameter"), Slot::Real(p)))
            .collect(),
        FeatureKind::Develop(_) => Vec::new(),
        FeatureKind::SmWallOnEdge(x) => {
            let mut rows = vec![
                (
                    d("Height", Length, "f_sm_wall_on_edge_height"),
                    r(&mut x.height),
                ),
                (
                    d("Angle", Angle, "f_sm_wall_on_edge_angle"),
                    r(&mut x.angle),
                ),
                (
                    d("Clearance", Length, "f_sm_wall_on_edge_clearance"),
                    r(&mut x.clearance),
                ),
            ];
            // A radius of its own is a parameter; the part's is the part's.
            if let Some(radius) = &mut x.radius {
                rows.push((
                    d("BendRadius", Length, "f_sm_wall_on_edge_radius"),
                    r(radius),
                ));
            }
            rows.extend(sheet_metal::edge_rows(&mut x.limits, &mut x.ends, &mut x.up_to));
            rows
        }
        FeatureKind::SmFlange(x) => {
            let mut rows = vec![(d("Length", Length, "f_sm_flange_length"), r(&mut x.length))];
            // A hem's and a tear drop's turn follows from the shape.
            if let (crate::doc::SmFlangeShape::Flange, Some(angle)) = (x.shape, &mut x.angle) {
                rows.push((d("Angle", Angle, "f_sm_flange_angle"), r(angle)));
            }
            if let Some(radius) = &mut x.radius {
                rows.push((d("BendRadius", Length, "f_sm_flange_radius"), r(radius)));
            }
            rows.extend(sheet_metal::edge_rows(&mut x.limits, &mut x.ends, &mut x.up_to));
            rows.extend(sheet_metal::hem_rows(&mut x.gap, &mut x.roll, &mut x.flat_length));
            rows
        }
        FeatureKind::SmBendFromFlat(x) => {
            let mut rows = vec![(d("Angle", Angle, "f_sm_bend_angle"), r(&mut x.angle))];
            if let Some(radius) = &mut x.radius {
                rows.push((d("BendRadius", Length, "f_sm_bend_radius_own"), r(radius)));
            }
            if let Some(step) = &mut x.step {
                rows.push((d("StepHeight", Length, "f_sm_joggle_height"), r(step)));
            }
            rows
        }
        FeatureKind::SmWall(x) => sheet_metal::wall_rows(x),
        FeatureKind::SmClose(x) => sheet_metal::close_rows(x),
        FeatureKind::SmRolled(x) => sheet_metal::rolled_rows(x),
        FeatureKind::SmTransition(x) => sheet_metal::transition_rows(x),
        FeatureKind::SmFromSolid(x) => sheet_metal::from_solid_rows(x),
        FeatureKind::SmStamp(x) => sheet_metal::stamp_rows(x),
        FeatureKind::SmMark(x) => sheet_metal::mark_rows(x),
        FeatureKind::SmCorners(x) => {
            let mut rows = vec![(d("Size", Length, "f_sm_corners_size"), r(&mut x.size))];
            if let Some(second) = &mut x.second {
                rows.push((d("SecondSize", Length, "f_sm_corners_second"), r(second)));
            }
            if x.skip_below > 0.0 {
                let skip = d("SkipBelow", Length, "f_sm_corners_skip");
                rows.push((skip, r(&mut x.skip_below)));
            }
            rows
        }
        FeatureKind::SheetMetalParameters(p) => {
            let mut rows = vec![
                (
                    d("Thickness", Length, "f_sm_thickness"),
                    r(&mut p.thickness),
                ),
                (
                    d("BendRadius", Length, "f_sm_bend_radius"),
                    r(&mut p.bend_radius),
                ),
                (
                    d("MinimumBendRadius", Length, "f_sm_min_bend_radius"),
                    r(&mut p.min_bend_radius),
                ),
                (
                    d("ReliefRadialLength", Length, "f_sm_relief_l1"),
                    r(&mut p.relief_l1),
                ),
                (
                    d("ReliefAxialLength", Length, "f_sm_relief_l2"),
                    r(&mut p.relief_l2),
                ),
            ];
            // A typed K factor is a parameter; the DIN one follows T and R.
            if let crate::doc::SmKFactor::Value(k) = &mut p.k_factor {
                rows.push((d("KFactor", Real, "f_sm_k_factor"), r(k)));
            }
            // A typed corner relief size likewise; the default is T + R.
            if let Some(radius) = &mut p.corner_radius {
                rows.push((
                    d("CornerReliefRadius", Length, "f_sm_corner_radius"),
                    r(radius),
                ));
            }
            rows
        }
        FeatureKind::MatchSurface(x) => {
            let mut rows = vec![(d("Tension", Real, "f_ff_match_tension"), r(&mut x.tension))];
            if let Some(depth) = &mut x.depth {
                rows.push((d("Depth", Integer, "f_ff_match_depth"), c(depth)));
            }
            rows
        }
        // A Rebuild's counts and degrees per direction (freeform.rs).
        FeatureKind::Rebuild(x) => {
            let [cu, cv] = &mut x.count;
            let [du, dv] = &mut x.degree;
            let mut rows = vec![
                (d("Count\\U", Integer, "f_ff_count_u"), c(cu)),
                (d("Count\\V", Integer, "f_ff_count_v"), c(cv)),
                (d("Degree\\U", Integer, "f_ff_degree_u"), c(du)),
                (d("Degree\\V", Integer, "f_ff_degree_v"), c(dv)),
            ];
            if let Some(within) = &mut x.within {
                rows.push((d("Deviation", Length, "f_ff_within"), r(within)));
            }
            rows
        }
        FeatureKind::SolidConversion(x) => vec![
            (d("Tolerance", Length, "f_gt_convert_solid_tolerance"), r(&mut x.tolerance)),
            (d("FaceBudget", Integer, "f_gt_convert_solid_budget"), c(&mut x.face_budget)),
        ],
        FeatureKind::MouldHalves(m) => {
            let [x, y, z] = &mut m.shrinkage;
            let mut rows = vec![
                (d("Shrinkage X", Real, "f_mould_shrink_x"), r(x)),
                (d("Shrinkage Y", Real, "f_mould_shrink_y"), r(y)),
                (d("Shrinkage Z", Real, "f_mould_shrink_z"), r(z)),
                (d("Side", Length, "f_mould_side"), r(&mut m.side)),
                (d("Above", Length, "f_mould_above"), r(&mut m.above)),
                (d("Below", Length, "f_mould_below"), r(&mut m.below)),
            ];
            if m.walls == crate::mould_halves::Walls::Height {
                rows.push((d("Height", Length, "f_mould_height"), r(&mut m.height)));
            }
            rows
        }
        FeatureKind::MoveFace(x) => vec![match &mut x.way {
            MoveWay::Shift { distance, .. } => {
                (d("Distance", Length, "f_move_face_distance"), r(distance))
            }
            MoveWay::Turn { angle, .. } => (d("Angle", Angle, "f_move_face_angle"), r(angle)),
            MoveWay::Size { radius } => (d("Radius", Length, "f_move_face_radius"), r(radius)),
        }],
        FeatureKind::RemoveFace(_)
        | FeatureKind::ReplaceFace(_)
        | FeatureKind::RemoveLump(_)
        | FeatureKind::UnionTrim(_)
        | FeatureKind::SolidCombine(_)
        | FeatureKind::AxisToAxis(_) => Vec::new(),
        FeatureKind::Combine(_)
        | FeatureKind::Spine(_)
        | FeatureKind::IsoCurve(_)
        | FeatureKind::Extremum(_)
        | FeatureKind::ExtremumPolar(_)
        | FeatureKind::SewSurface(_) => Vec::new(),
        FeatureKind::TritangentFillet(_) => Vec::new(),
        FeatureKind::FaceFillet(f) => fillet::face_fillet(f),
        FeatureKind::BladedWheel(x) => bladed_wheel::rows(x),
        FeatureKind::Volute(x) => volute::rows(x),
        FeatureKind::MouldHoles(x) => mould_holes::rows(x),
        FeatureKind::Lens(x) => lens::rows(x),
        FeatureKind::StandardPart(x) => standard_part::rows(x),
        FeatureKind::Frame(x) => frame::rows(x),
        FeatureKind::Layup(x) if x.mirrored.is_some() => Vec::new(),
        FeatureKind::Layup(x) => vec![
            (d("Slope", Real, "f_layup_slope"), r(&mut x.slope)),
            (d("Border", Length, "f_layup_border"), r(&mut x.border)),
        ],
        FeatureKind::CableBundle(x) => cable_bundle::rows(x),
        FeatureKind::PipeRun(x) => vec![
            (d("Fall", Real, "f_pipe_fall"), r(&mut x.fall)),
            (d("Give", Angle, "f_pipe_give"), r(&mut x.give)),
            (d("Cover", Length, "f_pipe_cover"), r(&mut x.cover)),
            (d("SawCut", Length, "f_pipe_saw"), r(&mut x.saw)),
            (
                d("HolderSpacing", Length, "f_pipe_holders"),
                r(&mut x.holders),
            ),
        ],
        FeatureKind::Hose(x) => vec![
            (d("Length", Length, "f_hose_length"), r(&mut x.length)),
            (d("LengthChange", Real, "f_hose_change"), r(&mut x.change)),
            (d("Outer", Length, "f_hose_outer"), r(&mut x.outer)),
            (d("Inner", Length, "f_hose_inner"), r(&mut x.inner)),
            (d("LeastRadius", Length, "f_hose_least"), r(&mut x.least)),
            (d("MostTwist", Angle, "f_hose_twist"), r(&mut x.twist)),
            (d("Mass", Real, "f_hose_mass"), r(&mut x.mass)),
            (d("Stiffness", Real, "f_hose_stiffness"), r(&mut x.stiffness)),
        ],
        // new-tool: parameters
        FeatureKind::Hole(h) => hole::rows(h),
        FeatureKind::Translation(t) => vec![
            (d("Distance", Length, "f_tr_distance"), r(&mut t.distance)),
            (d("X", Length, "f_tr_x"), r(&mut t.vector.x)),
            (d("Y", Length, "f_tr_y"), r(&mut t.vector.y)),
            (d("Z", Length, "f_tr_z"), r(&mut t.vector.z)),
        ],
        FeatureKind::Rotation(t) => vec![(d("Angle", Angle, "f_rot_angle"), r(&mut t.angle))],
        FeatureKind::Scaling(s) => vec![(d("Ratio", Real, "f_scale_ratio"), r(&mut s.ratio))],
        FeatureKind::Affinity(a) => {
            let [x, y, z] = &mut a.ratios;
            vec![
                (d("Ratio X", Real, "f_aff_x"), r(x)),
                (d("Ratio Y", Real, "f_aff_y"), r(y)),
                (d("Ratio Z", Real, "f_aff_z"), r(z)),
            ]
        }
        FeatureKind::RectPattern(p) => {
            let (a, b) = (&mut p.first, &mut p.second);
            vec![
                (
                    d("FirstDirection\\Instances", Integer, "f_pat_instances1"),
                    c(&mut a.instances),
                ),
                (
                    d("FirstDirection\\Spacing", Length, "f_pat_spacing1"),
                    r(&mut a.spacing),
                ),
                (
                    d("FirstDirection\\Length", Length, "f_pat_length1"),
                    r(&mut a.length),
                ),
                (
                    d("SecondDirection\\Instances", Integer, "f_pat_instances2"),
                    c(&mut b.instances),
                ),
                (
                    d("SecondDirection\\Spacing", Length, "f_pat_spacing2"),
                    r(&mut b.spacing),
                ),
                (
                    d("SecondDirection\\Length", Length, "f_pat_length2"),
                    r(&mut b.length),
                ),
                // Position of Object in Pattern.
                (
                    d("FirstDirection\\Row", Integer, "f_pat_row1"),
                    c(&mut a.row),
                ),
                (
                    d("SecondDirection\\Row", Integer, "f_pat_row2"),
                    c(&mut b.row),
                ),
            ]
        }
        FeatureKind::CircPattern(p) => vec![
            (
                d("Instances", Integer, "f_cp_instances"),
                c(&mut p.instances),
            ),
            (d("AngularSpacing", Angle, "f_cp_angle"), r(&mut p.angle)),
            (d("TotalAngle", Angle, "f_cp_total"), r(&mut p.total)),
            (
                d("Crown\\Circles", Integer, "f_cp_circles"),
                c(&mut p.crown.circles),
            ),
            (
                d("Crown\\Spacing", Length, "f_cp_circle_spacing"),
                r(&mut p.crown.spacing),
            ),
            (
                d("Crown\\Thickness", Length, "f_cp_crown_thickness"),
                r(&mut p.crown.thickness),
            ),
            // Position of Object in Pattern.
            (d("Row", Integer, "f_cp_row_angular"), c(&mut p.row)),
            (
                d("Crown\\Row", Integer, "f_cp_row_radial"),
                c(&mut p.crown.row),
            ),
        ],
        FeatureKind::RefPoint(p) => match p {
            PointDef::Coordinates { x, y, z, .. } => vec![
                (d("X", Length, "f_pt_x"), r(x)),
                (d("Y", Length, "f_pt_y"), r(y)),
                (d("Z", Length, "f_pt_z"), r(z)),
            ],
            PointDef::OnCurve {
                distance, ratio, ..
            } => vec![
                (d("Length", Length, "f_pt_distance"), r(distance)),
                (d("Ratio", Real, "f_pt_ratio"), r(ratio)),
            ],
            PointDef::OnPlane { h, v, .. } => vec![
                (d("H", Length, "f_pt_h"), r(h)),
                (d("V", Length, "f_pt_v"), r(v)),
            ],
            PointDef::Between { ratio, .. } => vec![(d("Ratio", Real, "f_pt_ratio"), r(ratio))],
            PointDef::OnSurface {
                distance, across, ..
            } => {
                let mut rows = vec![(d("Length", Length, "f_pt_distance"), r(distance))];
                if let Some(v) = across {
                    rows.push((d("Across", Length, "f_pt_across"), r(v)));
                }
                rows
            }
            PointDef::Center { .. }
            | PointDef::TangentOnCurve { .. }
            | PointDef::Middle { .. }
            | PointDef::Nearest { .. }
            | PointDef::Explicit { .. } => Vec::new(),
        },
        FeatureKind::RefLine(l) => match l {
            LineDef::PointPoint { start, end, .. }
            | LineDef::PointDirection { start, end, .. }
            | LineDef::Normal { start, end, .. }
            | LineDef::TangentToCurve { start, end, .. }
            | LineDef::Bitangent { start, end, .. }
            | LineDef::Bisecting { start, end, .. } => vec![
                (d("Start", Length, "f_ln_start"), r(start)),
                (d("End", Length, "f_ln_end"), r(end)),
            ],
            LineDef::AngleToCurve {
                angle, start, end, ..
            } => vec![
                (d("Angle", Angle, "f_ln_angle"), r(angle)),
                (d("Start", Length, "f_ln_start"), r(start)),
                (d("End", Length, "f_ln_end"), r(end)),
            ],
            LineDef::Explicit { .. } => Vec::new(),
        },
        FeatureKind::AxisSystem(AxisSystemDef::Euler {
            at: [x, y, z],
            angles: [first, second, third],
            ..
        }) => vec![
            (d("X", Length, "f_as_at_x"), r(x)),
            (d("Y", Length, "f_as_at_y"), r(y)),
            (d("Z", Length, "f_as_at_z"), r(z)),
            (d("Angle1", Angle, "f_as_angle1"), r(first)),
            (d("Angle2", Angle, "f_as_angle2"), r(second)),
            (d("Angle3", Angle, "f_as_angle3"), r(third)),
        ],
        FeatureKind::RefPlane(p) => match p {
            PlaneDef::Offset { offset, .. } => {
                vec![(d("Offset", Length, "f_pl_offset"), r(offset))]
            }
            PlaneDef::Angle { angle, .. } => vec![(d("Angle", Angle, "f_pl_angle"), r(angle))],
            PlaneDef::Equation { a, b, c, d: dd, .. } => vec![
                (d("A", Real, "f_pl_a"), r(a)),
                (d("B", Real, "f_pl_b"), r(b)),
                (d("C", Real, "f_pl_c"), r(c)),
                (d("D", Length, "f_pl_d"), r(dd)),
            ],
            PlaneDef::Between { ratio, .. } => vec![(d("Ratio", Real, "f_pl_ratio"), r(ratio))],
            _ => Vec::new(),
        },
        // No stored number: references only, or derived values.
        FeatureKind::Plane(_)
        | FeatureKind::Body
        | FeatureKind::Sketch(_)
        | FeatureKind::SmCutout(_)
        | FeatureKind::SmOutline(_)
        | FeatureKind::Symmetry(_)
        | FeatureKind::Add(_)
        | FeatureKind::Remove(_)
        | FeatureKind::Intersect(_)
        | FeatureKind::Assemble(_)
        | FeatureKind::UserPattern(_)
        | FeatureKind::Mirror(_)
        | FeatureKind::GeometricalSet(_)
        | FeatureKind::AxisSystems
        | FeatureKind::AxisSystem(_)
        | FeatureKind::Intersection(_)
        | FeatureKind::Boundary(_)
        | FeatureKind::Invert(_)
        | FeatureKind::CloseSurface(_)
        | FeatureKind::DatumSolid(_)
        | FeatureKind::Piece(_)
        | FeatureKind::DatumShape(_)
        | FeatureKind::Mesh(_)
        | FeatureKind::Artisan(_)
        | FeatureKind::SurfaceSplit(_)
        | FeatureKind::Trim(_)
        | FeatureKind::Disassemble(_)
        // Control Points edits are numbered parameters
        // (`Edit.<n>\Distance`, [`edit_params`]).
        | FeatureKind::ControlPoints(_)
        | FeatureKind::MatchCurve(_)
        // A cage is points, moved in its dialog.
        | FeatureKind::CageSkin(_)
        // Named parameters ([`implicit_params`]).
        | FeatureKind::Implicit(_)
        | FeatureKind::MeshConversion(_)
        | FeatureKind::Measure(_) => Vec::new(),
        FeatureKind::PointRepetition(x) => {
            // The range is kept while the points lie on a curve, like the
            // unused numbers of any other mode, and so are its relations.
            let t = x.formal.param_kind();
            let mut rows = vec![
                (d("Instances", Integer, "f_rep_count"), c(&mut x.count)),
                (d("First", t, "f_rep_first"), r(&mut x.first)),
                (d("Last", t, "f_rep_last"), r(&mut x.last)),
            ];
            if let Some(spacing) = &mut x.spacing {
                rows.push((d("Spacing", Length, "f_rep_spacing"), r(spacing)));
            }
            rows
        }
        FeatureKind::Corner(_)
        | FeatureKind::Deform(_)
        | FeatureKind::SurfacePattern(_)
        | FeatureKind::Near(_)
        | FeatureKind::Untrim(_) => shaping::slots(kind),
        FeatureKind::ConnectCurve(x) => vec![
            (
                d("FirstTension", Real, "f_connect_tension1"),
                r(&mut x.first.tension),
            ),
            (
                d("SecondTension", Real, "f_connect_tension2"),
                r(&mut x.second.tension),
            ),
        ],
    }
}

pub use keys::PARAM_KEYS;

/// The path prefix of a shell's or a thickness's other-thickness face:
/// `OtherThickness.<n>` (1-based, in the order the faces were selected).
const OTHER_THICKNESS: &str = "OtherThickness.";

/// The dialog rows that edit the last other-thickness face picked.
const OTHER_KEYS: [&str; 2] = ["f_shell_other_thickness", "f_thickness_other_value"];

/// The path prefix of the outside thickness a shell's other-thickness face
/// has of its own: `OtherOutside.<n>`, the same face as
/// `OtherThickness.<n>`. Only faces that have one are parameters.
const OTHER_OUTSIDE: &str = "OtherOutside.";

/// The dialog row that edits the outside thickness of the last face picked.
const OTHER_OUTSIDE_KEY: &str = "f_shell_other_outside";

/// The outside thickness of a shell's other-thickness face at `path`, when
/// the face has one.
fn other_outside<'a>(kind: &'a mut FeatureKind, path: &str) -> Option<&'a mut f64> {
    let FeatureKind::Shell(s) = kind else {
        return None;
    };
    let n: usize = path.strip_prefix(OTHER_OUTSIDE)?.parse().ok()?;
    s.others.get_mut(n.checked_sub(1)?)?.outside.as_mut()
}

/// The other-thickness faces of a shell or a thickness, and the key of
/// the dialog row that edits them.
fn others_of(kind: &mut FeatureKind) -> Option<(&mut Vec<OtherThickness>, &'static str)> {
    match kind {
        FeatureKind::Shell(s) => Some((&mut s.others, OTHER_KEYS[0])),
        FeatureKind::Thickness(t) => Some((&mut t.others, OTHER_KEYS[1])),
        _ => None,
    }
}

/// The thickness of an other-thickness face at `path`.
fn other_thickness<'a>(kind: &'a mut FeatureKind, path: &str) -> Option<&'a mut f64> {
    let (others, _) = others_of(kind)?;
    let n: usize = path.strip_prefix(OTHER_THICKNESS)?.parse().ok()?;
    Some(&mut others.get_mut(n.checked_sub(1)?)?.thickness)
}

/// The other-thickness faces of a shell or a thickness as parameters. The
/// dialog's Other thickness row edits the last one picked.
fn other_params(kind: &FeatureKind) -> Vec<FieldParam> {
    let (others, key) = match kind {
        FeatureKind::Shell(s) => (&s.others, OTHER_KEYS[0]),
        FeatureKind::Thickness(t) => (&t.others, OTHER_KEYS[1]),
        _ => return Vec::new(),
    };
    let mut out: Vec<FieldParam> = others
        .iter()
        .enumerate()
        .map(|(i, o)| FieldParam {
            path: format!("{OTHER_THICKNESS}{}", i + 1),
            shown: format!("{OTHER_THICKNESS}{}", i + 1),
            kind: Length,
            key,
            value: o.thickness,
        })
        .collect();
    if matches!(kind, FeatureKind::Shell(_)) {
        out.extend(others.iter().enumerate().filter_map(|(i, o)| {
            Some(FieldParam {
                path: format!("{OTHER_OUTSIDE}{}", i + 1),
                shown: format!("{OTHER_OUTSIDE}{}", i + 1),
                kind: Length,
                key: OTHER_OUTSIDE_KEY,
                value: o.outside?,
            })
        }));
    }
    out
}

/// The numbers of a feature that come in a list of its own: a polyline's
/// corners with a radius of their own (`Corner.<n>\Radius`, the corner's
/// point counted from 1) and a Multi-Pad's or Multi-Pocket's regions
/// (`Domain.<n>\FirstLength`, `Domain.<n>\SecondLength`, in the order they
/// are listed). Each is edited in the dialog on the corner or the region
/// chosen there; the table lists them all.
fn list_slots(kind: &mut FeatureKind) -> Vec<(String, ParamKind, &'static str, Slot<'_>)> {
    match kind {
        FeatureKind::Polyline(x) => x
            .corners
            .iter_mut()
            .map(|c| {
                (
                    format!("Corner.{}\\Radius", c.point + 1),
                    Length,
                    "f_gsd_corner_radius",
                    Slot::Real(&mut c.radius),
                )
            })
            .collect(),
        FeatureKind::Spline(x) => surfaces::spline_shapes(&mut x.shapes),
        FeatureKind::Helix(x) => surfaces::helix_parts(x),
        FeatureKind::Corner(x) => surfaces::corner_radii(x),
        FeatureKind::Deform(x) => shaping::cage_moves(x),
        FeatureKind::MultiSectionsSurface(x) => surfaces::section_tensions(x),
        FeatureKind::Sweep(x) => surfaces::sweep_places(x),
        FeatureKind::Fill(x) => surfaces::side_tensions(x),
        FeatureKind::ThickSurface(x) => surfaces::face_offsets(x),
        FeatureKind::EdgeFillet(f) => fillet::own_values(f),
        FeatureKind::SkinFillet(x) => fillet::own_values(&mut x.fillet),
        FeatureKind::DraftAngle(x) => part_options::draft_points(x),
        FeatureKind::Lens(x) => lens::surfaces(x),
        FeatureKind::Frame(x) => frame::plates(x),
        FeatureKind::RectPattern(p) => part_options::rect_steps(p),
        FeatureKind::CircPattern(p) => part_options::circ_steps(p),
        FeatureKind::UserPattern(p) => part_options::fill(p),
        FeatureKind::Pad(e) | FeatureKind::Pocket(e) => e
            .domains
            .iter_mut()
            .enumerate()
            .flat_map(|(i, dm)| {
                [
                    (
                        format!("Domain.{}\\FirstLength", i + 1),
                        Length,
                        "f_length",
                        Slot::Real(&mut dm.first),
                    ),
                    (
                        format!("Domain.{}\\SecondLength", i + 1),
                        Length,
                        "f_length2",
                        Slot::Real(&mut dm.second),
                    ),
                ]
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// The list numbers of a feature as parameters ([`list_slots`]).
fn list_params(kind: &FeatureKind) -> Vec<FieldParam> {
    let mut copy = kind.clone();
    list_slots(&mut copy)
        .into_iter()
        .map(|(path, kind, key, slot)| FieldParam {
            shown: path.clone(),
            path,
            kind,
            key,
            value: slot.get(),
        })
        .collect()
}

/// The path prefix of a Control Points edit: `Edit.<n>\<field>` (1-based,
/// in the order the edits were made).
const EDIT: &str = "Edit.";

/// The numbers of one Control Points edit: the field, its kind and the
/// dialog row that edits it (the dialog edits the last edit).
const EDIT_FIELDS: [(&str, ParamKind, &str); 11] = [
    ("Distance", Length, "f_ff_cp_distance"),
    ("X", Length, "f_ff_cp_x"),
    ("Y", Length, "f_ff_cp_y"),
    ("Z", Length, "f_ff_cp_z"),
    ("Radius", Integer, "f_ff_cp_radius"),
    ("RadiusV", Integer, "f_ff_cp_radius_v"),
    ("Angle", Angle, "f_ff_cp_angle"),
    ("FactorX", Real, "f_ff_cp_factor_x"),
    ("FactorY", Real, "f_ff_cp_factor_y"),
    ("FactorZ", Real, "f_ff_cp_factor_z"),
    ("Rounds", Integer, "f_ff_cp_rounds"),
];

/// Has `edit` a use for the number `field`? Those every edit has are always
/// listed.
fn edit_has(edit: &crate::freeform::CpEdit, field: &str) -> bool {
    use crate::freeform::CpMode;
    match field {
        "RadiusV" => edit.apart && edit.across.is_some(),
        "Angle" => edit.mode == CpMode::Turn,
        "FactorX" | "FactorY" | "FactorZ" => edit.mode == CpMode::Scale,
        "Rounds" => edit.mode == CpMode::Smooth,
        _ => true,
    }
}

/// The number of a Control Points edit at `path`, with its kind.
fn edit_slot<'a>(kind: &'a mut FeatureKind, path: &str) -> Option<(ParamKind, Slot<'a>)> {
    let FeatureKind::ControlPoints(x) = kind else {
        return None;
    };
    let (n, field) = path.strip_prefix(EDIT)?.split_once('\\')?;
    let n: usize = n.parse().ok()?;
    let e = x.edits.get_mut(n.checked_sub(1)?)?;
    Some(match field {
        "Distance" => (Length, Slot::Real(&mut e.distance)),
        "X" => (Length, Slot::Real(&mut e.vector[0])),
        "Y" => (Length, Slot::Real(&mut e.vector[1])),
        "Z" => (Length, Slot::Real(&mut e.vector[2])),
        "Radius" => (Integer, Slot::Count(&mut e.radius)),
        "RadiusV" => (Integer, Slot::Count(&mut e.across.as_mut()?.radius)),
        "Angle" => (Angle, Slot::Real(&mut e.angle)),
        "FactorX" => (Real, Slot::Real(&mut e.factors[0])),
        "FactorY" => (Real, Slot::Real(&mut e.factors[1])),
        "FactorZ" => (Real, Slot::Real(&mut e.factors[2])),
        "Rounds" => (Integer, Slot::Count(&mut e.rounds)),
        _ => return None,
    })
}

/// The edits of a Control Points feature as parameters.
fn edit_params(kind: &FeatureKind) -> Vec<FieldParam> {
    let FeatureKind::ControlPoints(x) = kind else {
        return Vec::new();
    };
    x.edits
        .iter()
        .enumerate()
        .flat_map(|(i, e)| {
            let used = EDIT_FIELDS.iter().filter(move |f| edit_has(e, f.0));
            used.map(move |&(field, kind, key)| {
                let path = format!("{EDIT}{}\\{field}", i + 1);
                FieldParam {
                    shown: path.clone(),
                    path,
                    kind,
                    key,
                    value: match field {
                        "Distance" => e.distance,
                        "X" => e.vector[0],
                        "Y" => e.vector[1],
                        "Z" => e.vector[2],
                        "RadiusV" => e.across.map_or(0.0, |a| f64::from(a.radius)),
                        "Angle" => e.angle,
                        "FactorX" => e.factors[0],
                        "FactorY" => e.factors[1],
                        "FactorZ" => e.factors[2],
                        "Rounds" => f64::from(e.rounds),
                        _ => f64::from(e.radius),
                    },
                }
            })
        })
        .collect()
}

/// The path prefix of a sketch point's coordinate:
/// `Point.<element id>\H` or `\V`.
const POINT: &str = "Point.";

/// The stored path of a sketch point's H or V coordinate.
pub fn point_path(id: crate::sketch::ElementId, v: bool) -> String {
    format!("{POINT}{}\\{}", id.0, if v { "V" } else { "H" })
}

/// The point element and axis (`true`: V) a coordinate path names.
pub fn point_of(path: &str) -> Option<(crate::sketch::ElementId, bool)> {
    let (n, axis) = path.strip_prefix(POINT)?.split_once('\\')?;
    let v = match axis {
        "H" => false,
        "V" => true,
        _ => return None,
    };
    Some((n.parse().ok().map(crate::sketch::ElementId)?, v))
}

/// The coordinate of a sketch point element that is not projected geometry.
fn point_value(s: &Sketch, path: &str) -> Option<f64> {
    let (id, v) = point_of(path)?;
    match s.element(id).filter(|_| s.link(id).is_none())?.curve {
        crate::sketch::SketchEntity::Point { p } => Some(if v { p.y } else { p.x }),
        _ => None,
    }
}

/// The coordinates of a sketch's points, after its dimensions.
fn point_params(s: &Sketch) -> impl Iterator<Item = FieldParam> + '_ {
    s.elements.iter().flat_map(|e| {
        [false, true].into_iter().filter_map(|v| {
            let path = point_path(e.id, v);
            Some(FieldParam {
                value: point_value(s, &path)?,
                shown: path.clone(),
                path,
                kind: Length,
                key: if v { "pc_v" } else { "pc_h" },
            })
        })
    })
}

/// The path prefix of a sketch dimension: `Dimension.<constraint id>`.
const DIMENSION: &str = "Dimension.";

/// The stored path of a sketch's dimension.
pub fn dimension_path(id: ConstraintId) -> String {
    format!("{DIMENSION}{}", id.0)
}

/// The constraint a dimension path names.
pub fn dimension_of(path: &str) -> Option<ConstraintId> {
    path.strip_prefix(DIMENSION)?.parse().ok().map(ConstraintId)
}

/// The word a dimension is shown with (`Sketch.1\Length.3`): the constraint's
/// kind word of the constraint (a distance is an `Offset`).
fn dimension_word(kind: &ConstraintKind) -> &'static str {
    crate::constrain::constraint_kind_name(kind)
}

fn dimension_kind(kind: &ConstraintKind) -> ParamKind {
    match kind {
        ConstraintKind::Angle { .. }
        | ConstraintKind::ArcAngle { .. }
        | ConstraintKind::Pattern { .. } => Angle,
        _ => Length,
    }
}

/// One parameter of a feature, as it is now.
#[derive(Clone, Debug, PartialEq)]
pub struct FieldParam {
    /// The stored path.
    pub path: String,
    /// The path as shown (a dimension by its kind: `Length.3`).
    pub shown: String,
    pub kind: ParamKind,
    /// The dialog row that edits it.
    pub key: &'static str,
    /// mm, radians, or the count.
    pub value: f64,
}

/// The dialog row key of an Artisan output: none edits it (the graph
/// gives its value; a formula cannot drive it).
const ARTISAN_KEY: &str = "f_artisan_output";

/// The published numbers of an Artisan feature as parameters
/// (`Artisan.1\count`): read only, made again by every update.
fn artisan_params(a: &crate::artisan::Artisan) -> Vec<FieldParam> {
    a.results
        .numbers
        .iter()
        .map(|(path, v)| FieldParam {
            path: path.clone(),
            shown: path.clone(),
            kind: Real,
            key: ARTISAN_KEY,
            value: *v,
        })
        .collect()
}

/// The dialog rows of the named parameters of a Generative Texture
/// feature; a name none of them edits is `f_gt_param`.
const GT_KEYS: [(&str, &str, ParamKind); 51] = [
    ("Cell", "f_gt_cell", Length),
    ("Wall", "f_gt_wall", Length),
    ("Skin", "f_gt_skin", Length),
    ("Thickness", "f_gt_thickness", Length),
    ("Offset", "f_gt_offset", Length),
    ("Blend", "f_gt_blend", Length),
    ("Tolerance", "f_gt_tolerance", Length),
    (PREVIEW_CELL, "f_gt_preview_cell", Length),
    ("Radius", "f_gt_radius", Length),
    ("WallEnd", "f_gt_wall_end", Length),
    ("WallFar", "f_gt_wall_far", Length),
    ("RadiusEnd", "f_gt_radius_end", Length),
    ("RadiusFar", "f_gt_radius_far", Length),
    ("WallMost", "f_gt_wall_most", Length),
    ("RadiusMost", "f_gt_radius_most", Length),
    ("Voxel", "f_gt_voxel", Length),
    ("Band", "f_gt_band", Length),
    ("Smooth", "f_gt_smooth", Length),
    ("Holes", "f_gt_holes", Length),
    ("Pieces", "f_gt_pieces", Real),
    ("Range", "f_gt_range", Length),
    ("CellEnd", "f_gt_cell_end", Length),
    ("Sleeve", "f_gt_sleeve", Length),
    ("Depth", "f_gt_depth", Length),
    ("Falloff", "f_gt_falloff", Length),
    ("Size", "f_gt_size", Real),
    ("Seed", "f_gt_seed", Real),
    ("TurnX", "f_gt_turn_x", Angle),
    ("TurnY", "f_gt_turn_y", Angle),
    ("TurnZ", "f_gt_turn_z", Angle),
    ("ShiftX", "f_gt_shift_x", Length),
    ("ShiftY", "f_gt_shift_y", Length),
    ("ShiftZ", "f_gt_shift_z", Length),
    ("Density", "f_gt_density", Real),
    ("SkinSide", "f_gt_skin_side", Length),
    ("SkinTop", "f_gt_skin_top", Length),
    ("SkinBottom", "f_gt_skin_bottom", Length),
    ("Turn", "f_gt_turn", Angle),
    ("WallNear", "f_gt_wall_near", Length),
    ("Near", "f_gt_near", Length),
    ("Share", "f_gt_share_goal", Real),
    ("OneSide", "f_gt_one_side", Real),
    ("Round", "f_gt_round", Real),
    ("RoundEven", "f_gt_run", Real),
    ("Ends", "f_gt_ends", Real),
    ("Flat", "f_gt_flat", Angle),
    ("Bridge", "f_gt_bridge", Length),
    ("Once", "f_gt_once", Real),
    ("MiddleU", "f_gt_middle_u", Length),
    ("MiddleV", "f_gt_middle_v", Length),
    ("Inverted", "f_gt_inverted", Real),
];
/// The row of an Image Texture's `Cell`: the image's width.
const GT_IMAGE_WIDTH_KEY: &str = "f_gt_image_width";
const GT_OTHER_KEY: &str = "f_gt_param";
/// The path of an implicit feature's preview cell size.
const PREVIEW_CELL: &str = "PreviewCell";

/// The slot of a Generative Texture feature's parameter at `path`: a
/// named parameter of its expression, its preview cell or a conversion's
/// tolerance (implicit.rs).
fn implicit_slot<'a>(kind: &'a mut FeatureKind, path: &str) -> Option<&'a mut f64> {
    match kind {
        FeatureKind::Implicit(x) => {
            if path == PREVIEW_CELL {
                return Some(&mut x.cell);
            }
            x.params
                .iter_mut()
                .find(|p| p.name == path)
                .map(|p| &mut p.value)
        }
        FeatureKind::MeshConversion(x) => (path == "Tolerance").then_some(&mut x.tolerance),
        _ => None,
    }
}

/// The parameters of a Generative Texture feature: lengths, but for names
/// no generator writes (a hand-written graph's), which are plain numbers.
fn implicit_params(kind: &FeatureKind) -> Option<Vec<FieldParam>> {
    use crate::implicit::{Generator, SurfacePattern};
    let named: Vec<(String, f64)> = match kind {
        FeatureKind::Implicit(x) => x
            .params
            .iter()
            .map(|p| (p.name.clone(), p.value))
            .chain([(PREVIEW_CELL.to_string(), x.cell)])
            .collect(),
        FeatureKind::MeshConversion(x) => vec![("Tolerance".to_string(), x.tolerance)],
        _ => return None,
    };
    let image = matches!(
        kind,
        FeatureKind::Implicit(x)
            if x.generator == Generator::SurfaceTexture(SurfacePattern::Image)
    );
    Some(
        named
            .into_iter()
            .map(|(path, value)| {
                let known = GT_KEYS.iter().find(|k| k.0 == path);
                FieldParam {
                    shown: path.clone(),
                    kind: known.map_or(Real, |k| k.2),
                    key: match known {
                        Some(_) if image && path == "Cell" => GT_IMAGE_WIDTH_KEY,
                        Some(k) => k.1,
                        None => GT_OTHER_KEY,
                    },
                    path,
                    value,
                }
            })
            .collect(),
    )
}

/// Is the parameter at `path` one that no formula or value can set (an
/// Artisan output)?
pub fn read_only(kind: &FeatureKind) -> bool {
    matches!(kind, FeatureKind::Artisan(_))
}

/// The dimensions of a sketch as parameters.
pub fn dimension_params(sketch: &Sketch) -> Vec<FieldParam> {
    sketch
        .constraints
        .iter()
        .filter_map(|c| {
            Some(FieldParam {
                path: dimension_path(c.id),
                shown: format!("{}.{}", dimension_word(&c.kind), c.name_number()),
                kind: dimension_kind(&c.kind),
                key: "f_value",
                value: c.kind.value()?.abs(),
            })
        })
        .collect()
}

/// Writes into `kind` the values its pattern mode derives from the others: a
/// parameter the mode does not take as an input reports what the pattern makes,
/// shown greyed, instead of the value last typed for another mode.
/// Circular pattern: Complete crown has the angular spacing 360 deg / instances
/// and the total angle 360 deg; Instance(s) & angular spacing the total angle
/// from the first instance to the last; Instance(s) & total angle the spacing;
/// Angular spacing & total angle the count. A rectangular direction likewise.
/// Values that give no layout (an error the build reports) and single instances
/// stay as stored.
pub fn derive(kind: &mut FeatureKind) {
    use crate::doc::{AngularMode, SpacingMode};
    match kind {
        FeatureKind::CircPattern(p) => {
            let Ok((n, step)) = p.layout() else {
                return;
            };
            match p.mode {
                AngularMode::CompleteCrown => {
                    p.angle = std::f64::consts::TAU / f64::from(n.max(1));
                    p.total = std::f64::consts::TAU;
                }
                AngularMode::InstancesAngle if n >= 2 => p.total = step * f64::from(n - 1),
                AngularMode::InstancesTotal if n >= 2 => p.angle = step,
                AngularMode::AngleTotal => p.instances = n,
                AngularMode::Unequal if n >= 2 => p.total = step * f64::from(n - 1),
                _ => {}
            }
        }
        FeatureKind::RectPattern(p) => {
            for dir in [&mut p.first, &mut p.second] {
                let Ok((n, step)) = dir.layout() else {
                    continue;
                };
                match dir.mode {
                    SpacingMode::InstancesSpacing | SpacingMode::Unequal if n >= 2 => {
                        dir.length = step * f64::from(n - 1)
                    }
                    SpacingMode::InstancesLength if n >= 2 => dir.spacing = step,
                    SpacingMode::SpacingLength => dir.instances = n,
                    _ => {}
                }
            }
        }
        _ => {}
    }
}

/// Every parameter of a feature, in a fixed order; values a pattern mode
/// derives are reported as the pattern makes them ([`derive`]).
pub fn params(kind: &FeatureKind) -> Vec<FieldParam> {
    if let FeatureKind::Sketch(s) = kind {
        let mut out = dimension_params(s);
        out.extend(point_params(s));
        return out;
    }
    if let FeatureKind::Artisan(a) = kind {
        return artisan_params(a);
    }
    if let Some(ps) = implicit_params(kind) {
        return ps;
    }
    let mut copy = kind.clone();
    derive(&mut copy);
    let mut out: Vec<FieldParam> = slots(&mut copy)
        .into_iter()
        .map(|(desc, slot)| FieldParam {
            path: desc.path.to_owned(),
            shown: desc.path.to_owned(),
            kind: desc.kind,
            key: desc.key,
            value: slot.get(),
        })
        .collect();
    out.extend(other_params(kind));
    out.extend(edit_params(kind));
    out.extend(list_params(kind));
    out
}

/// The kind and value of the parameter at `path`.
pub fn get(kind: &FeatureKind, path: &str) -> Option<(ParamKind, f64)> {
    if let FeatureKind::Artisan(a) = kind {
        return a.results.number(path).map(|v| (Real, v));
    }
    if let Some(ps) = implicit_params(kind) {
        return ps
            .into_iter()
            .find(|p| p.path == path)
            .map(|p| (p.kind, p.value));
    }
    if let FeatureKind::Sketch(s) = kind {
        if point_of(path).is_some() {
            return point_value(s, path).map(|v| (Length, v));
        }
        let c = s.constraint(dimension_of(path)?)?;
        return Some((dimension_kind(&c.kind), c.kind.value()?.abs()));
    }
    let mut copy = kind.clone();
    if let Some(v) = other_thickness(&mut copy, path) {
        return Some((Length, *v));
    }
    if let Some(v) = other_outside(&mut copy, path) {
        return Some((Length, *v));
    }
    if let Some((k, slot)) = edit_slot(&mut copy, path) {
        return Some((k, slot.get()));
    }
    if let Some((_, k, _, slot)) = list_slots(&mut copy).into_iter().find(|(p, ..)| p == path) {
        return Some((k, slot.get()));
    }
    derive(&mut copy);
    slots(&mut copy)
        .into_iter()
        .find(|(desc, _)| desc.path == path)
        .map(|(desc, slot)| (desc.kind, slot.get()))
}

/// Writes `v` into the parameter at `path`; false when there is none. A
/// count is rounded and kept at 0 or more.
pub fn set(kind: &mut FeatureKind, path: &str, v: f64) -> bool {
    if let (FeatureKind::StandardPart(part), standard_part::SIZE) = (&mut *kind, path) {
        return standard_part::resize(&mut part.choice, v);
    }
    if let (FeatureKind::Frame(x), standard_part::SIZE) = (&mut *kind, path) {
        return match &mut x.section.profile {
            crate::frame::Profile::Library(choice) => standard_part::resize(choice, v),
            crate::frame::Profile::Drawn(_) => false,
        };
    }
    if let FeatureKind::Sketch(s) = kind {
        if let Some((id, axis_v)) = point_of(path) {
            if point_value(s, path).is_none() {
                return false;
            }
            let Some(e) = s.elements.iter_mut().find(|e| e.id == id) else {
                return false;
            };
            if let crate::sketch::SketchEntity::Point { p } = &mut e.curve {
                if axis_v {
                    p.y = v;
                } else {
                    p.x = v;
                }
            }
            return true;
        }
        let Some(id) = dimension_of(path) else {
            return false;
        };
        return match s
            .constraints
            .iter_mut()
            .find(|c| c.id == id && c.kind.value().is_some())
        {
            Some(c) => {
                // A dimension's parameter is its value as shown: never
                // negative, an angle's sense is the order of its lines, so
                // writing the shown value moves nothing.
                c.kind.set_value(v);
                true
            }
            None => false,
        };
    }
    if matches!(
        kind,
        FeatureKind::Implicit(_) | FeatureKind::MeshConversion(_)
    ) {
        return match implicit_slot(kind, path) {
            Some(x) => {
                *x = v;
                true
            }
            None => false,
        };
    }
    if let Some(t) = other_thickness(kind, path) {
        *t = v;
        return true;
    }
    if let Some(t) = other_outside(kind, path) {
        *t = v;
        return true;
    }
    if let Some((_, mut slot)) = edit_slot(kind, path) {
        slot.set(v);
        return true;
    }
    if let Some((.., mut slot)) = list_slots(kind).into_iter().find(|(p, ..)| p == path) {
        slot.set(v);
        return true;
    }
    match slots(kind).into_iter().find(|(desc, _)| desc.path == path) {
        Some((_, mut slot)) => {
            slot.set(v);
            true
        }
        None => false,
    }
}

/// Must the parameter at `path` be 0 or more: a count, or a sketch
/// dimension (a formula giving less is an error)?
pub fn non_negative(kind: &FeatureKind, path: &str) -> bool {
    match kind {
        FeatureKind::Sketch(_) => dimension_of(path).is_some(),
        _ => get(kind, path).is_some_and(|(k, _)| k == Integer),
    }
}

/// The stored path of a parameter written as shown (`Length.3` of a sketch
/// is `Dimension.3`); paths of other kinds are shown as stored. Any case.
pub fn path_of_shown(kind: &FeatureKind, shown: &str) -> Option<String> {
    params(kind)
        .into_iter()
        .find(|p| p.shown.eq_ignore_ascii_case(shown) || p.path.eq_ignore_ascii_case(shown))
        .map(|p| p.path)
}

/// The shown path of the stored `path`.
pub fn shown_of_path(kind: &FeatureKind, path: &str) -> Option<String> {
    params(kind)
        .into_iter()
        .find(|p| p.path == path)
        .map(|p| p.shown)
}

/// The path of the parameter the dialog row `key` edits (a shell's Other
/// thickness row edits the last face picked).
pub fn path_of_key(kind: &FeatureKind, key: &str) -> Option<String> {
    if OTHER_KEYS.contains(&key) {
        return other_params(kind)
            .into_iter()
            .filter(|p| p.key == key)
            .last()
            .map(|p| p.path);
    }
    if EDIT_FIELDS.iter().any(|f| f.2 == key) {
        // The dialog edits the last edit.
        return edit_params(kind)
            .into_iter()
            .filter(|p| p.key == key)
            .last()
            .map(|p| p.path);
    }
    if key == OTHER_OUTSIDE_KEY {
        // The last face picked, when it has an outside thickness of its own.
        let FeatureKind::Shell(s) = kind else {
            return None;
        };
        let n = s.others.len();
        return s
            .others
            .last()?
            .outside
            .map(|_| format!("{OTHER_OUTSIDE}{n}"));
    }
    // A row shared by list items (a Multi-Pad's region lengths after the
    // pad's own, a polyline's corners) edits the last one.
    params(kind)
        .into_iter()
        .filter(|p| p.key == key)
        .last()
        .map(|p| p.path)
}

/// The dialog row that edits the parameter at `path`.
pub fn key_of_path(kind: &FeatureKind, path: &str) -> Option<&'static str> {
    params(kind)
        .into_iter()
        .find(|p| p.path == path)
        .map(|p| p.key)
}

#[cfg(test)]
mod tests;
