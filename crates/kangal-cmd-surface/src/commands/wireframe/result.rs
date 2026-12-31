// SPDX-License-Identifier: AGPL-3.0-or-later
//! The feature a dialog makes, its preview, and whether picks suit its tool.

use super::super::feature::Outcome;
use super::tool::Need;
use super::{Tool, WireCommand};
use crate::body::Body;
use crate::command::Cx;
use crate::doc::{
    FeatureId, FeatureKind, Reference, Rotation, RotationMode, Scaling, Symmetry, Translation,
    TranslationMode,
};
use crate::extract::Extract;
use crate::gsd_curve::{GsdHelix, GsdParallel, GsdSpline, HelixType};
use crate::gsd_primitive::{GsdCylinder, GsdSphere};
use crate::operations as ops;
use crate::operations::{Disassemble, Invert, Join, Motion, Moved};
use crate::reference::final_body;
use crate::spline_ways::{SplineEnd, SplineWay};
use crate::wireframe as wf;
use crate::wireframe::{Boundary, CircleMode, Intersection, Polyline, Projection, WireCircle};

impl WireCommand {
    /// The feature the values describe; `None` while a box is empty.
    pub(super) fn data(&self) -> Option<FeatureKind> {
        Some(match self.tool {
            Tool::Circle => {
                let mut x = WireCircle::new(self.mode);
                x.radius = self.radius;
                x.start = self.start;
                x.end = self.end;
                x.whole = self.whole;
                x.solution = self.solution;
                x.other_part = self.other_part;
                match self.mode {
                    CircleMode::TwoElements | CircleMode::ThreeElements => {
                        let n = self.mode.touched();
                        x.elements = (0..n).map(|k| self.one(k)).collect::<Option<Vec<_>>>()?;
                        x.support = self.one(n);
                    }
                    CircleMode::CenterElement => {
                        x.center = Some(self.one(0)?);
                        x.elements = vec![self.one(1)?];
                        x.support = self.one(2);
                    }
                    CircleMode::ThreePoints => {
                        x.points = (0..3).map(|k| self.one(k)).collect::<Option<Vec<_>>>()?;
                    }
                    CircleMode::CenterRadius => {
                        x.center = Some(self.one(0)?);
                        x.support = Some(self.one(1)?);
                    }
                    CircleMode::CenterPoint => {
                        x.center = Some(self.one(0)?);
                        x.support = Some(self.one(1)?);
                        x.points = vec![self.one(2)?];
                    }
                }
                FeatureKind::Circle(x)
            }
            Tool::Polyline => {
                if self.boxes[0].len() < 2 {
                    return None;
                }
                let n = self.boxes[0].len();
                FeatureKind::Polyline(Polyline {
                    points: self.boxes[0].clone(),
                    radius: self.radius,
                    closed: self.closed,
                    // Only corners there are now: an open polyline's ends
                    // have none.
                    corners: self
                        .corners
                        .iter()
                        .filter(|c| self.corner_range().contains(&c.point) && c.point < n)
                        .cloned()
                        .collect(),
                })
            }
            Tool::Helix => FeatureKind::Helix(GsdHelix {
                start: Some(self.one(0)?),
                axis: Some(self.one(1)?),
                // What another type keeps is not written.
                coils: match self.helix.kind {
                    HelixType::Parts => self.helix.coils.clone(),
                    _ => Vec::new(),
                },
                profile: self.one(2).filter(|_| self.helix.kind == HelixType::Parts),
                ..self.helix.clone()
            }),
            Tool::Spline => {
                // One element can give many points (a repetition).
                if self.boxes[0].is_empty() {
                    return None;
                }
                let way = self.ways.way;
                let through = way == SplineWay::Through;
                let ended = through || way == SplineWay::Control;
                let supported = way != SplineWay::Conic;
                if way == SplineWay::Shortest {
                    self.one(1)?;
                }
                // A neighbour that is not picked yet is waited for.
                let end = |k: usize| -> Option<Option<Reference>> {
                    let waits = self.ways.ends[k] != SplineEnd::Direction && !self.closed;
                    match self.one(k + 1).filter(|_| ended) {
                        None if waits && ended => None,
                        held => Some(held),
                    }
                };
                let as_given = |k: usize| match ended {
                    true => self.ways.ends[k],
                    false => SplineEnd::Direction,
                };
                FeatureKind::Spline(GsdSpline {
                    points: self.boxes[0].clone(),
                    start_tangent: end(0)?,
                    end_tangent: end(1)?,
                    closed: self.closed && through,
                    tangents: if self.closed || !through {
                        Vec::new()
                    } else {
                        self.all_tangents()
                    },
                    support: self.one(self.support_box()).filter(|_| supported),
                    shapes: match self.closed || !through {
                        true => Vec::new(),
                        false => (self.shapes.iter())
                            .filter(|s| s.point < self.boxes[0].len())
                            .cloned()
                            .collect(),
                    },
                    way,
                    degree: (way == SplineWay::Control).then_some(self.ways.degree),
                    parameter: self.conic_of_three().then_some(self.ways.parameter),
                    start_as: as_given(0),
                    end_as: as_given(1),
                })
            }
            Tool::Parallel => FeatureKind::Parallel(GsdParallel {
                curve: Some(self.one(0)?),
                support: Some(self.one(1)?),
                law: self.one(2),
                through: self.one(3),
                ..self.parallel.clone()
            }),
            Tool::Sphere => FeatureKind::Sphere(GsdSphere {
                center: Some(self.one(0)?),
                axis_system: self.one(1),
                radius: self.radius,
                ..self.sphere.clone()
            }),
            Tool::Cylinder => FeatureKind::Cylinder(GsdCylinder {
                point: Some(self.one(0)?),
                direction: Some(self.one(1)?),
                radius: self.radius,
                ..self.cylinder.clone()
            }),
            Tool::Intersection => FeatureKind::Intersection(Intersection {
                extend_first: self.extend[0] && !self.area,
                extend_second: self.extend[1] && !self.area,
                passing: self.passing && !self.area,
                area: self.area,
                ..Intersection::new(self.one(0)?, self.one(1)?)
            }),
            Tool::Projection => {
                if self.boxes[0].is_empty() {
                    return None;
                }
                FeatureKind::Projection(Projection {
                    projected: self.boxes[0].clone(),
                    support: self.one(1)?,
                    direction: if self.along { Some(self.one(2)?) } else { None },
                    nearest: self.nearest,
                    smooth: if self.smoothing > 0 {
                        self.deviation
                    } else {
                        0.0
                    },
                    smooth_curvature: self.smoothing == 2,
                })
            }
            Tool::Boundary => FeatureKind::Boundary(Boundary {
                from: self.one(0)?,
                propagation: self.propagation,
                limits: self.boxes[1..3].iter().flatten().cloned().collect(),
                other_part: self.other_part,
            }),
            Tool::Extract => {
                if self.boxes[0].is_empty() {
                    return None;
                }
                FeatureKind::Extract(Extract {
                    elements: self.boxes[0].clone(),
                    propagation: self.propagation,
                    complement: self.complement,
                    angle: self.turn,
                })
            }
            Tool::Join => {
                if self.boxes[0].is_empty() {
                    return None;
                }
                FeatureKind::Join(Join {
                    elements: self.boxes[0].clone(),
                    connexity: self.connexity,
                    tangency: self.tangency,
                    distance: self.merge,
                    simplify: self.simplify,
                    simplify_curved: self.simplify_curved,
                    left_out: self.boxes[1].clone(),
                    angle: self.tangent,
                })
            }
            Tool::Invert => FeatureKind::Invert(Invert {
                element: self.one(0)?,
            }),
            Tool::Disassemble => FeatureKind::Disassemble(Disassemble {
                element: self.one(0)?,
                cells: self.cells,
                index: self.index,
            }),
            Tool::Translate | Tool::Rotate | Tool::Symmetry | Tool::Scaling => {
                let element = self.one(0)?;
                let motion = match self.tool {
                    Tool::Translate => Motion::Translation(Translation {
                        mode: self.tr_mode,
                        direction: match self.tr_mode {
                            TranslationMode::Direction => Some(self.one(1)?),
                            TranslationMode::Coordinates | TranslationMode::PointToPoint => None,
                        },
                        distance: self.distance,
                        vector: self.vector,
                        points: match self.tr_mode {
                            TranslationMode::PointToPoint => vec![self.one(1)?, self.one(2)?],
                            _ => Vec::new(),
                        },
                    }),
                    Tool::Rotate => Motion::Rotation(Rotation {
                        mode: self.rot_mode,
                        axis: match self.rot_mode {
                            RotationMode::ThreePoints => None,
                            _ => Some(self.one(1)?),
                        },
                        angle: self.angle,
                        elements: match self.rot_mode {
                            RotationMode::AxisAngle => Vec::new(),
                            RotationMode::AxisTwoElements => vec![self.one(2)?, self.one(3)?],
                            RotationMode::ThreePoints => {
                                vec![self.one(1)?, self.one(2)?, self.one(3)?]
                            }
                        },
                    }),
                    Tool::Symmetry => Motion::Symmetry(Symmetry {
                        reference: self.one(1)?,
                    }),
                    _ => Motion::Scaling(Scaling {
                        reference: self.one(1)?,
                        ratio: self.ratio,
                    }),
                };
                FeatureKind::Moved(Moved { element, motion })
            }
        })
    }

    pub(super) fn result(&self, cx: &Cx) -> Outcome<Body> {
        let Some(kind) = self.data() else {
            return Outcome::Missing("err_gsd_missing");
        };
        // A new Projection or Extract of several elements makes one
        // feature each: each must work on its own; the preview shows them
        // together when they go together, else the first.
        let split = split_elements(&kind, self.editing, &self.boxes);
        if split.len() > 1 {
            let mut first = None;
            for k in split {
                let out = self.outcome(cx, k);
                if out.ready().is_err() {
                    return out;
                }
                first.get_or_insert(out);
            }
            let together = self.outcome(cx, kind);
            return if together.ready().is_ok() {
                together
            } else {
                first.expect("several")
            };
        }
        self.outcome(cx, kind)
    }

    /// What `kind` makes, as the model is now.
    fn outcome(&self, cx: &Cx, kind: FeatureKind) -> Outcome<Body> {
        let editing = self.editing;
        if kind
            .depends_on()
            .iter()
            .any(|&f| editing.is_some_and(|me| f == me || cx.doc.is_downstream(f, me)))
        {
            return Outcome::Failed("err_ref_later".into());
        }
        let feature = editing.unwrap_or(FeatureId(0));
        let body = |f: FeatureId| cx.build.body(cx.build.home(f));
        let (doc, built) = (&cx.doc, &cx.build);
        Outcome::of(match &kind {
            FeatureKind::Circle(x) => wf::circle(doc, built, x, feature, &body),
            FeatureKind::Polyline(x) => wf::polyline(doc, built, x, feature, &body),
            FeatureKind::Sphere(x) => crate::gsd_primitive::sphere(doc, built, x, feature, &body),
            FeatureKind::Helix(x) => {
                crate::gsd_curve::helix(doc, built, x, feature, editing, &body)
            }
            FeatureKind::Spline(x) => {
                crate::gsd_curve::spline(doc, built, x, feature, editing, &body)
            }
            FeatureKind::Parallel(x) => crate::gsd_curve::parallel(doc, built, x, feature, &body),
            FeatureKind::Cylinder(x) => {
                crate::gsd_primitive::cylinder(doc, built, x, feature, editing, &body)
            }
            FeatureKind::Intersection(x) => wf::intersection(doc, built, x, feature, &body),
            FeatureKind::Projection(x) => wf::projection(doc, built, x, feature, &body),
            FeatureKind::Boundary(x) => wf::boundary(doc, built, x, feature, &body),
            FeatureKind::Extract(x) => crate::extract::extract(built, x, feature, &body),
            FeatureKind::Join(x) => ops::join(doc, built, x, feature, &body),
            FeatureKind::Invert(x) => ops::invert(doc, built, x, feature, &body),
            FeatureKind::Disassemble(x) => ops::disassemble(doc, built, x, feature, &body),
            FeatureKind::Moved(x) => ops::moved(doc, built, x, editing, &body),
            _ => Err("err_gsd_missing".into()),
        })
    }

    /// Polyline: the points that are corners (an open polyline's ends are
    /// not).
    pub(super) fn corner_range(&self) -> std::ops::Range<usize> {
        let n = self.boxes[0].len();
        if n < 3 {
            0..0
        } else if self.closed {
            0..n
        } else {
            1..n - 1
        }
    }

    /// Polyline: the radius at corner `point`.
    pub(super) fn corner_radius(&self, point: usize) -> f64 {
        self.corners
            .iter()
            .find(|c| c.point == point)
            .map_or(self.radius, |c| c.radius)
    }

    /// After a change of a transformation's mode: the boxes after the
    /// element are emptied, the first empty box is active.
    pub(super) fn clear_motion_boxes(&mut self) {
        for k in 1..4 {
            self.boxes[k].clear();
            self.picks[k].clear();
        }
        self.active = usize::from(!self.boxes[0].is_empty());
    }

    /// Is it a transformation (Translate, Rotate, Symmetry, Scaling)?
    pub(super) fn moves(&self) -> bool {
        matches!(
            self.tool,
            Tool::Translate | Tool::Rotate | Tool::Symmetry | Tool::Scaling
        )
    }

    /// Does `reference` suit a box that needs `need`, as the model is now?
    pub(super) fn suits(cx: &Cx, tool: Tool, need: Need, reference: &Reference) -> bool {
        if need == Need::Law {
            return matches!(reference, Reference::Plane(id)
                if cx.doc.feature(*id).is_some_and(|f| matches!(f.kind, FeatureKind::Law(_))));
        }
        if need == Need::AxisSystem {
            return crate::gsd_primitive::axis_system_axes(&cx.doc, &cx.build, reference).is_ok();
        }
        if let Reference::Plane(id) = reference {
            if crate::mesh_tools::section::is_mesh(&cx.doc, &cx.build, *id) {
                return tool == Tool::Intersection;
            }
        }
        let body = final_body(&cx.build);
        let mut geo = wf::Geo::default();
        if wf::gather(&cx.doc, &cx.build, &body, reference, &mut geo).is_err() {
            return false;
        }
        let only_points = geo.curves.is_empty() && geo.faces.is_empty() && geo.planes.is_empty();
        match need {
            Need::Point => only_points && geo.points.len() == 1,
            // A repetition's points are picked all at once.
            Need::Points => {
                only_points
                    && !geo.points.is_empty()
                    && (tool == Tool::Spline || geo.points.len() == 1)
            }
            Need::Plane => {
                geo.curves.is_empty()
                    && geo.points.is_empty()
                    && (geo.planes.len() == 1 && geo.faces.is_empty()
                        || geo.planes.is_empty()
                            && geo.faces.len() == 1
                            && geo.faces[0].0.solid.faces[geo.faces[0].1].plane().is_some())
            }
            Need::Support | Need::Face => {
                geo.curves.is_empty()
                    && geo.points.is_empty()
                    && match geo.planes.len() {
                        0 if need == Need::Face => geo.faces.len() == 1,
                        0 => !geo.faces.is_empty(),
                        1 => geo.faces.is_empty(),
                        _ => false,
                    }
            }
            Need::Curve => geo.points.is_empty() && !geo.curves.is_empty() && !geo.has_surfaces(),
            Need::Element | Need::Many => true,
            Need::Elements => geo.faces.is_empty() && geo.planes.is_empty(),
            Need::Touched => {
                !geo.has_surfaces() && (geo.points.len() == 1) == geo.curves.is_empty()
            }
            Need::Shape | Need::Shapes => Self::is_shape(cx, reference),
            Need::Direction
            | Need::Subs
            | Need::Axis
            | Need::SymmetryElement
            | Need::ScalingReference
            | Need::AxisSystem
            | Need::Law
            | Need::RefPoint
            | Need::RotationElement => false,
        }
    }

    /// Is `reference` a whole surface or curve result, or a sketch, a
    /// reference Line or Point (these are taken as curves and points)?
    pub(super) fn is_shape(cx: &Cx, reference: &Reference) -> bool {
        let Reference::Plane(id) = reference else {
            return false;
        };
        if let Some(made) = wf::element_body(&cx.doc, &cx.build, &final_body(&cx.build), *id) {
            return made.is_ok();
        }
        cx.doc
            .feature(*id)
            .is_some_and(|f| f.kind.is_geometry_feature())
            && cx.build.body(*id).is_some_and(|b| {
                matches!(
                    b.solid.kind(),
                    Some(
                        kangal_kernel::brep::BodyKind::Sheet | kangal_kernel::brep::BodyKind::Wire
                    )
                )
            })
    }

    /// What a pick in the support box stands for: a curved face of a surface
    /// for the whole surface, which a curve crosses face by face; a flat one
    /// for its plane.
    pub(super) fn support(cx: &Cx, r: Reference) -> Reference {
        let mut geo = wf::Geo::default();
        let body = final_body(&cx.build);
        let known = wf::gather(&cx.doc, &cx.build, &body, &r, &mut geo).is_ok();
        match geo.faces.as_slice() {
            [(body, f)] if known && body.solid.faces[*f].plane().is_none() => Self::whole(cx, r),
            _ => r,
        }
    }

    /// The whole feature a pick stands for in a surface or curve box: a
    /// face or edge of a result stands for the result (as when the
    /// surface is selected).
    pub(super) fn whole(cx: &Cx, r: Reference) -> Reference {
        if let Reference::Sub(_) = r {
            if let Some(&owner) = r.features().last() {
                if cx
                    .doc
                    .feature(owner)
                    .is_some_and(|f| f.kind.is_geometry_feature())
                {
                    return Reference::Plane(owner);
                }
            }
        }
        r
    }
}

/// A new Projection or Extract of several elements as one feature per element
/// , a new Intersection of two lists as one feature per pair; empty for
/// anything else.
pub(super) fn split_elements(
    kind: &FeatureKind,
    editing: Option<FeatureId>,
    boxes: &[Vec<Reference>; 5],
) -> Vec<FeatureKind> {
    if editing.is_some() {
        return Vec::new();
    }
    match kind {
        FeatureKind::Intersection(x) if boxes[0].len() > 1 || boxes[1].len() > 1 => boxes[0]
            .iter()
            .flat_map(|a| {
                boxes[1].iter().map(move |b| {
                    FeatureKind::Intersection(Intersection {
                        first: a.clone(),
                        second: b.clone(),
                        ..x.clone()
                    })
                })
            })
            .collect(),
        FeatureKind::Projection(x) if x.projected.len() > 1 => x
            .projected
            .iter()
            .map(|e| {
                FeatureKind::Projection(Projection {
                    projected: vec![e.clone()],
                    ..x.clone()
                })
            })
            .collect(),
        FeatureKind::Extract(x) if x.elements.len() > 1 && !x.complement => x
            .elements
            .iter()
            .map(|e| {
                FeatureKind::Extract(Extract {
                    elements: vec![e.clone()],
                    ..x.clone()
                })
            })
            .collect(),
        _ => Vec::new(),
    }
}
