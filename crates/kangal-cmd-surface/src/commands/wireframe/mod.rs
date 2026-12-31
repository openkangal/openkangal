// SPDX-License-Identifier: AGPL-3.0-or-later
//! The wireframe and operation dialogs of Surface Design
//! (surfaces S1b and S1c, docs/design/wireframe.md and join.md): Circle,
//! Polyline, Intersection, Projection, Boundary, Extract, Join, Invert
//! Orientation, Disassemble, Translate, Rotate, Symmetry and Scaling, one
//! command type with the tool as its kind (core.md, "Variants of one
//! tool"). The operations hide their inputs when they are made;
//! Disassemble makes one feature per piece.
//!
//! Every dialog opens at once with its selection boxes; an empty box waits
//! (the prompt says what to pick, OK says what is missing). A box takes
//! whole features (a plane, a reference element, a sketch, a body, a
//! surface or curve), faces, edges and vertices, sketch elements and parts
//! of an axis system, each checked for what the box needs. The note row
//! says why the values make nothing; the preview shows the result.
//!
//! This file holds the command and how it starts; `tool` the tools and their
//! choices, `boxes` the selection boxes, `result` the feature made of them,
//! `dialog` the `Command` itself.

mod boxes;
mod dialog;
mod result;
mod space;
mod tool;

pub use tool::Tool;

use super::feature::Outcome;
use crate::command::Pick;
use crate::doc::{FeatureId, FeatureKind, Reference, RotationMode, TranslationMode};
use crate::gsd_curve::{GsdHelix, GsdParallel, PointTangent};
use crate::gsd_primitive::{GsdCylinder, GsdSphere};
use crate::operations::Motion;
use crate::spline_shape::PointShape;
use crate::wireframe::{CircleMode, CornerRadius, Propagation};
use kangal_kernel::geom::Mesh;
use tool::ListMode;

/// The note row of every wireframe dialog.
const NOTE: &str = "f_gsd_state";

/// A wireframe dialog.
pub struct WireCommand {
    tool: Tool,
    editing: Option<FeatureId>,
    /// What each box holds.
    boxes: [Vec<Reference>; 5],
    /// What each box shows, as of the last update.
    picks: [Vec<Pick>; 5],
    active: usize,
    mode: CircleMode,
    radius: f64,
    start: f64,
    end: f64,
    whole: bool,
    /// Circle touching elements: which one, and the other part of an arc.
    solution: u32,
    other_part: bool,
    closed: bool,
    /// Projection along a direction (else normal to the support).
    along: bool,
    /// Projection: only the nearest run of each curve.
    nearest: bool,
    /// Projection: 0 as it falls, 1 without corners, 2 without jumps of
    /// curvature either; and within what.
    smoothing: usize,
    deviation: f64,
    /// Intersection: which elements are taken as endless, lines passing each
    /// other, the area in place of the outline.
    extend: [bool; 2],
    passing: bool,
    area: bool,
    propagation: Propagation,
    /// Join: Check connexity, Check tangency, Merging distance.
    connexity: bool,
    tangency: bool,
    merge: f64,
    simplify: bool,
    simplify_curved: bool,
    /// Join: what Check tangency takes as tangent.
    tangent: f64,
    /// Extract: everything but the elements.
    complement: bool,
    /// Extract: how far a turn is still tangent.
    turn: f64,
    /// How a pick changes Join's list (Add Mode and Remove Mode):
    /// not stored, the dialog's own state.
    list_mode: ListMode,
    /// Disassemble: every face or edge apart (else domains), and which
    /// piece a redefinition keeps.
    cells: bool,
    index: u32,
    /// Translate: how the vector is given, distance and coordinates.
    tr_mode: TranslationMode,
    /// Rotate: how the axis and angle are given.
    rot_mode: RotationMode,
    /// A new transformation: Repeat object after OK, and how many more
    /// instances (each moves the one before it by the same motion).
    repeat: bool,
    instances: u32,
    distance: f64,
    vector: glam::DVec3,
    /// Rotate: the angle. Scaling: the ratio.
    angle: f64,
    ratio: f64,
    /// Translate, Rotate, Symmetry, Scaling: hide the elements on OK (the
    /// Hide/Show initial element; off: they stay shown, as they are
    /// left).
    hide_initial: bool,
    /// Sphere and Cylinder: the values (their references are in the
    /// boxes).
    sphere: GsdSphere,
    cylinder: GsdCylinder,
    /// Helix: the values (its references are in the boxes).
    helix: GsdHelix,
    /// Spline: the tangents at inner points other than the one shown
    /// (`tangent_point`, whose tangent is in the last box).
    tangents: Vec<PointTangent>,
    tangent_point: usize,
    /// Spline: tension and curvature, and the point the rows show; where a
    /// new point goes: 0 at the end, 1 after that point, 2 in its place.
    shapes: Vec<PointShape>,
    shape_point: usize,
    insert: usize,
    /// Spline: how it is made of its points, and what its ends go on from.
    ways: space::Ways,
    /// Helix of several parts: the one shown, and the thickness of the wire.
    coil: usize,
    wire: f64,
    /// Parallel Curve: the values (its references are in the boxes).
    parallel: GsdParallel,
    /// Polyline: the corners with a radius of their own, and the corner
    /// the Corner radius row shows (an index into the points).
    corners: Vec<CornerRadius>,
    corner: usize,
    result: Outcome<Mesh>,
}

impl WireCommand {
    pub fn new(tool: Tool) -> WireCommand {
        WireCommand {
            tool,
            editing: None,
            boxes: Default::default(),
            picks: Default::default(),
            active: 0,
            mode: CircleMode::CenterRadius,
            radius: match tool {
                Tool::Polyline => 0.0,
                Tool::Sphere | Tool::Cylinder => 20.0,
                _ => 10.0,
            },
            start: 0.0,
            end: std::f64::consts::PI,
            whole: true,
            solution: 0,
            other_part: false,
            closed: false,
            along: false,
            nearest: false,
            smoothing: 0,
            deviation: 0.1,
            extend: [false; 2],
            passing: false,
            area: false,
            propagation: if tool == Tool::Boundary {
                Propagation::Complete
            } else {
                Propagation::None
            },
            connexity: true,
            tangency: false,
            merge: kangal_kernel::sew::MERGE_DISTANCE,
            simplify: false,
            simplify_curved: true,
            tangent: kangal_kernel::sew::JoinOptions::default().angle,
            complement: false,
            turn: crate::extract::NEW_ANGLE,
            list_mode: ListMode::Standard,
            cells: true,
            index: 0,
            tr_mode: TranslationMode::Direction,
            rot_mode: RotationMode::AxisAngle,
            repeat: false,
            instances: 1,
            distance: 10.0,
            vector: glam::DVec3::ZERO,
            angle: 90f64.to_radians(),
            ratio: 1.0,
            hide_initial: false,
            sphere: GsdSphere::default(),
            cylinder: GsdCylinder::default(),
            helix: GsdHelix::default(),
            tangents: Vec::new(),
            tangent_point: 1,
            shapes: Vec::new(),
            shape_point: 0,
            insert: 0,
            ways: space::Ways::default(),
            coil: 0,
            wire: 2.0,
            parallel: GsdParallel::default(),
            corners: Vec::new(),
            corner: 1,
            result: Outcome::Missing("err_gsd_missing"),
        }
    }

    /// The dialog of feature `id` to redefine it.
    pub fn edit(id: FeatureId, kind: &FeatureKind) -> Option<WireCommand> {
        let mut c = match kind {
            FeatureKind::Circle(x) => {
                let mut c = WireCommand::new(Tool::Circle);
                c.mode = x.mode;
                c.radius = x.radius;
                c.start = x.start;
                c.end = x.end;
                c.whole = x.whole;
                c.solution = x.solution;
                c.other_part = x.other_part;
                match x.mode {
                    mode if mode.touched() > 0 => {
                        let held = x.center.iter().chain(&x.elements).chain(&x.support);
                        for (slot, r) in c.boxes.iter_mut().zip(held) {
                            *slot = vec![r.clone()];
                        }
                    }
                    CircleMode::ThreePoints => {
                        for (k, p) in x.points.iter().take(3).enumerate() {
                            c.boxes[k] = vec![p.clone()];
                        }
                    }
                    _ => {
                        c.boxes[0] = x.center.iter().cloned().collect();
                        c.boxes[1] = x.support.iter().cloned().collect();
                        c.boxes[2] = x.points.iter().take(1).cloned().collect();
                    }
                }
                c
            }
            FeatureKind::Sphere(x) => {
                let mut c = WireCommand::new(Tool::Sphere);
                c.radius = x.radius;
                c.boxes[0] = x.center.iter().cloned().collect();
                c.boxes[1] = x.axis_system.iter().cloned().collect();
                c.sphere = x.clone();
                c
            }
            FeatureKind::Cylinder(x) => {
                let mut c = WireCommand::new(Tool::Cylinder);
                c.radius = x.radius;
                c.boxes[0] = x.point.iter().cloned().collect();
                c.boxes[1] = x.direction.iter().cloned().collect();
                c.cylinder = x.clone();
                c
            }
            FeatureKind::Helix(x) => {
                let mut c = WireCommand::new(Tool::Helix);
                c.boxes[0] = x.start.iter().cloned().collect();
                c.boxes[1] = x.axis.iter().cloned().collect();
                c.boxes[2] = x.profile.iter().cloned().collect();
                // Turns at rest say how thick the wire is.
                if let [first, _, .., last] = x.coils.as_slice() {
                    if first.pitch == last.pitch_end {
                        c.wire = first.pitch / crate::spring::AT_REST;
                    }
                }
                c.helix = x.clone();
                c
            }
            FeatureKind::Spline(x) => {
                let mut c = WireCommand::new(Tool::Spline);
                c.boxes[0] = x.points.clone();
                c.boxes[1] = x.start_tangent.iter().cloned().collect();
                c.boxes[2] = x.end_tangent.iter().cloned().collect();
                c.closed = x.closed;
                c.ways = space::Ways {
                    way: x.way,
                    degree: x.degree.unwrap_or(crate::spline_ways::DEGREE),
                    parameter: x.parameter.unwrap_or(crate::spline_ways::PARAMETER),
                    ends: [x.start_as, x.end_as],
                };
                let support = c.support_box();
                c.boxes[support] = x.support.iter().cloned().collect();
                c.tangents = x.tangents.clone();
                c.shapes = x.shapes.clone();
                c.show_tangent(1);
                c
            }
            FeatureKind::Parallel(x) => {
                let mut c = WireCommand::new(Tool::Parallel);
                c.boxes[0] = x.curve.iter().cloned().collect();
                c.boxes[1] = x.support.iter().cloned().collect();
                c.boxes[2] = x.law.iter().cloned().collect();
                c.boxes[3] = x.through.iter().cloned().collect();
                c.parallel = x.clone();
                c
            }
            FeatureKind::Polyline(x) => {
                let mut c = WireCommand::new(Tool::Polyline);
                c.boxes[0] = x.points.clone();
                c.radius = x.radius;
                c.closed = x.closed;
                c.corners = x.corners.clone();
                c
            }
            FeatureKind::Intersection(x) => {
                let mut c = WireCommand::new(Tool::Intersection);
                c.boxes[0] = vec![x.first.clone()];
                c.boxes[1] = vec![x.second.clone()];
                c.extend = [x.extend_first, x.extend_second];
                c.passing = x.passing;
                c.area = x.area;
                c
            }
            FeatureKind::Projection(x) => {
                let mut c = WireCommand::new(Tool::Projection);
                c.boxes[0] = x.projected.clone();
                c.boxes[1] = vec![x.support.clone()];
                c.boxes[2] = x.direction.iter().cloned().collect();
                c.along = x.direction.is_some();
                c.nearest = x.nearest;
                if x.smooth != 0.0 {
                    c.smoothing = 1 + usize::from(x.smooth_curvature);
                    c.deviation = x.smooth;
                }
                c
            }
            FeatureKind::Boundary(x) => {
                let mut c = WireCommand::new(Tool::Boundary);
                c.boxes[0] = vec![x.from.clone()];
                c.propagation = x.propagation;
                for (slot, r) in c.boxes[1..].iter_mut().zip(&x.limits) {
                    *slot = vec![r.clone()];
                }
                c.other_part = x.other_part;
                c
            }
            FeatureKind::Extract(x) => {
                let mut c = WireCommand::new(Tool::Extract);
                c.boxes[0] = x.elements.clone();
                c.propagation = x.propagation;
                c.complement = x.complement;
                c.turn = x.angle;
                c
            }
            FeatureKind::Join(x) => {
                let mut c = WireCommand::new(Tool::Join);
                c.boxes[0] = x.elements.clone();
                c.connexity = x.connexity;
                c.tangency = x.tangency;
                c.merge = x.distance;
                c.simplify = x.simplify;
                c.simplify_curved = x.simplify_curved;
                c.boxes[1] = x.left_out.clone();
                c.tangent = x.angle;
                c
            }
            FeatureKind::Invert(x) => {
                let mut c = WireCommand::new(Tool::Invert);
                c.boxes[0] = vec![x.element.clone()];
                c
            }
            FeatureKind::Disassemble(x) => {
                let mut c = WireCommand::new(Tool::Disassemble);
                c.boxes[0] = vec![x.element.clone()];
                c.cells = x.cells;
                c.index = x.index;
                c
            }
            FeatureKind::Moved(x) => {
                let tool = match &x.motion {
                    Motion::Translation(_) => Tool::Translate,
                    Motion::Rotation(_) => Tool::Rotate,
                    Motion::Symmetry(_) => Tool::Symmetry,
                    Motion::Scaling(_) => Tool::Scaling,
                };
                let mut c = WireCommand::new(tool);
                c.boxes[0] = vec![x.element.clone()];
                c.boxes[1] = x.motion.reference().cloned().into_iter().collect();
                match &x.motion {
                    Motion::Translation(t) => {
                        c.tr_mode = t.mode;
                        c.distance = t.distance;
                        c.vector = t.vector;
                        if t.mode == TranslationMode::PointToPoint {
                            for (k, p) in t.points.iter().take(2).enumerate() {
                                c.boxes[k + 1] = vec![p.clone()];
                            }
                        }
                    }
                    Motion::Rotation(r) => {
                        c.rot_mode = r.mode;
                        c.angle = r.angle;
                        // The element boxes follow the axis (Axis and two
                        // elements) or stand alone (Three points).
                        let from = match r.mode {
                            RotationMode::ThreePoints => 1,
                            _ => 2,
                        };
                        for (k, e) in r.elements.iter().take(3).enumerate() {
                            if from + k < 4 {
                                c.boxes[from + k] = vec![e.clone()];
                            }
                        }
                    }
                    Motion::Symmetry(_) => {}
                    Motion::Scaling(s) => c.ratio = s.ratio,
                }
                c
            }
            _ => return None,
        };
        c.editing = Some(id);
        Some(c)
    }
}
