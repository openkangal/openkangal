// SPDX-License-Identifier: AGPL-3.0-or-later
//! The unknowns of a sketch: which numbers each element owns in the system.

use super::{free_curve, OWN};
use crate::sketch::{ElementId, Geom, Part, Ref, Sketch, SketchEntity};
use glam::DVec2;
use kangal_solve::{Affine, Along, Ellipse, Equation, Kind, ParamId, Point, System};

/// How the unknowns of a spline are laid out.
struct SplineUnknowns {
    closed: bool,
    points: usize,
    /// The points that have a handle, in the order of the handles.
    handles: Vec<u32>,
}

/// The system built from a sketch: unknowns per element, and the fixed
/// origin and axes.
pub(super) struct Model {
    pub(super) sys: System,
    /// Unknowns of each element, in the sketch's element order.
    pub(super) params: Vec<(ElementId, Vec<ParamId>)>,
    /// The spline elements: two unknowns per point and then two per handle,
    /// so their count does not tell the kind.
    splines: Vec<(ElementId, SplineUnknowns)>,
    /// The ellipses, with whether each is an elliptic arc.
    ellipses: Vec<(ElementId, bool)>,
    /// The infinite lines.
    pub(super) infinite: Vec<ElementId>,
    /// The splines and ellipses as they were, for equations on the curve
    /// itself (point on it, its offset).
    pub(super) free: Vec<(ElementId, SketchEntity)>,
    origin: Point,
    x_dir: Point,
    y_dir: Point,
}

impl Model {
    pub(super) fn new(sketch: &Sketch) -> Model {
        let mut sys = System::new();
        let origin = (sys.fixed(0.0), sys.fixed(0.0));
        let x_dir = (sys.fixed(1.0), sys.fixed(0.0));
        let y_dir = (sys.fixed(0.0), sys.fixed(1.0));
        let params = sketch
            .elements
            .iter()
            .map(|e| {
                let values: Vec<f64> = match e.curve {
                    SketchEntity::Spline {
                        ref points,
                        ref shape,
                        ..
                    } => points
                        .iter()
                        .copied()
                        .chain(shape.handles.iter().map(|h| h.tip))
                        .flat_map(|p| [p.x, p.y])
                        .collect(),
                    SketchEntity::Line { a, b } => vec![a.x, a.y, b.x, b.y],
                    SketchEntity::Circle { center, radius } => vec![center.x, center.y, radius],
                    SketchEntity::Arc { center, start, end } => vec![
                        center.x,
                        center.y,
                        start.distance(center),
                        start.x,
                        start.y,
                        end.x,
                        end.y,
                    ],
                    SketchEntity::Point { p } => vec![p.x, p.y],
                    SketchEntity::Ellipse {
                        center,
                        major,
                        minor,
                        arc,
                    } => {
                        let m = center + major;
                        let mut v = vec![center.x, center.y, m.x, m.y, minor];
                        if let Some([s, e]) = arc {
                            v.extend([s.x, s.y, e.x, e.y]);
                        }
                        v
                    }
                };
                // A projected or intersected element follows its 3D source:
                // its values are fixed, like the origin's
                // (sketch-projection.md).
                let linked = sketch.is_linked(e.id);
                let u = values
                    .into_iter()
                    .map(|v| if linked { sys.fixed(v) } else { sys.param(v) })
                    .collect();
                (e.id, u)
            })
            .collect::<Vec<(ElementId, Vec<ParamId>)>>();
        // An arc's ends stay on its circle. Added before any constraint, so
        // the diagnosis blames constraints, not the arc itself. A linked arc
        // needs none: nothing of it moves.
        for (id, u) in &params {
            if u.len() == 7 && !sketch.is_linked(*id) {
                for end in [(u[3], u[4]), (u[5], u[6])] {
                    sys.add(Equation::new(
                        Kind::Distance {
                            p: end,
                            q: (u[0], u[1]),
                            d: Affine::param(u[2]),
                        },
                        OWN,
                    ));
                }
            }
        }
        let splines = sketch
            .elements
            .iter()
            .filter_map(|e| match e.curve {
                SketchEntity::Spline {
                    closed,
                    ref points,
                    ref shape,
                    ..
                } => Some((
                    e.id,
                    SplineUnknowns {
                        closed,
                        points: points.len(),
                        handles: shape.handles.iter().map(|h| h.point).collect(),
                    },
                )),
                _ => None,
            })
            .collect();
        let ellipses: Vec<(ElementId, bool)> = sketch
            .elements
            .iter()
            .filter_map(|e| match e.curve {
                SketchEntity::Ellipse { arc, .. } => Some((e.id, arc.is_some())),
                _ => None,
            })
            .collect();
        // An elliptic arc's ends stay on its ellipse, like an arc's on its
        // circle.
        for (id, u) in &params {
            if ellipses.contains(&(*id, true)) && !sketch.is_linked(*id) {
                let e = Ellipse {
                    center: (u[0], u[1]),
                    major: (u[2], u[3]),
                    minor: u[4],
                };
                for p in [(u[5], u[6]), (u[7], u[8])] {
                    sys.add(Equation::new(Kind::PointEllipse { p, e }, OWN));
                }
            }
        }
        // An infinite line has two freedoms, its place and direction: its
        // two points keep their spacing, and the first keeps its place
        // along the line (measured from the origin), so neither slides.
        let infinite: Vec<ElementId> = sketch
            .elements
            .iter()
            .filter(|e| e.infinite)
            .map(|e| e.id)
            .collect();
        for (id, u) in &params {
            if !infinite.contains(id) || sketch.is_linked(*id) || u.len() != 4 {
                continue;
            }
            let (a, b) = ((u[0], u[1]), (u[2], u[3]));
            let (pa, pb) = (
                DVec2::new(sys.value(u[0]), sys.value(u[1])),
                DVec2::new(sys.value(u[2]), sys.value(u[3])),
            );
            let Some(dir) = (pb - pa).try_normalize() else {
                continue;
            };
            sys.add(Equation::new(
                Kind::Distance {
                    p: a,
                    q: b,
                    d: Affine::value(pa.distance(pb)),
                },
                OWN,
            ));
            sys.add(Equation::new(
                Kind::DirectedDistance {
                    p: a,
                    q: origin,
                    along: Along::Line { a, b },
                    d: Affine::value(pa.dot(dir)),
                },
                OWN,
            ));
        }
        let free = free_curve::curves(sketch);
        Model {
            sys,
            params,
            splines,
            ellipses,
            infinite,
            free,
            origin,
            x_dir,
            y_dir,
        }
    }

    pub(super) fn unknowns(&self, id: ElementId) -> Option<&[ParamId]> {
        self.params
            .iter()
            .find(|p| p.0 == id)
            .map(|p| p.1.as_slice())
    }

    /// Whether element `id` is a spline, and then whether it is closed.
    pub(super) fn spline(&self, id: ElementId) -> Option<bool> {
        self.layout(id).map(|s| s.closed)
    }

    fn layout(&self, id: ElementId) -> Option<&SplineUnknowns> {
        self.splines.iter().find(|s| s.0 == id).map(|s| &s.1)
    }

    /// The points of a spline that have a handle.
    pub(super) fn handles(&self, id: ElementId) -> &[u32] {
        self.layout(id).map_or(&[], |s| &s.handles)
    }

    fn is_line(&self, id: ElementId) -> bool {
        self.spline(id).is_none() && self.unknowns(id).is_some_and(|u| u.len() == 4)
    }

    /// Whether element `id` is an ellipse, and then whether it is an arc.
    pub(super) fn ellipse_kind(&self, id: ElementId) -> Option<bool> {
        self.ellipses.iter().find(|s| s.0 == id).map(|s| s.1)
    }

    /// The ellipse (or the ellipse of the elliptic arc) a curve or centre
    /// reference stands for.
    pub(super) fn ellipse(&self, r: &Ref) -> Option<Ellipse> {
        match r.geom {
            Geom::Element(id) if matches!(r.part, Part::Curve | Part::Center) => {
                self.ellipse_kind(id)?;
                let u = self.unknowns(id)?;
                Some(Ellipse {
                    center: (u[0], u[1]),
                    major: (u[2], u[3]),
                    minor: u[4],
                })
            }
            _ => None,
        }
    }

    /// The two points of a direction: a line or axis, or the first axis of
    /// an ellipse (centre to the end of its first semi-axis), which
    /// horizontal, vertical, parallel, perpendicular and angle constraints
    /// orient.
    /// `Part::FarSide`: run backwards (`angle_sector`).
    pub(super) fn direction(&self, r: &Ref) -> Option<(Point, Point)> {
        if r.part == Part::FarSide {
            let whole = self.direction(&super::angle_sector::curve_of(*r))?;
            return Some(super::angle_sector::along(r, whole));
        }
        self.line(r).or_else(|| {
            if r.part != Part::Curve {
                return None;
            }
            self.ellipse(r).map(|e| (e.center, e.major))
        })
    }

    /// The point a reference stands for, if it is a point.
    pub(super) fn point(&self, r: &Ref) -> Option<Point> {
        match (r.geom, r.part) {
            (Geom::Origin, _) => Some(self.origin),
            (Geom::Element(id), part) => {
                let u = self.unknowns(id)?;
                if let Some(s) = self.layout(id) {
                    let k = match part {
                        Part::Handle(p) => s.points + s.handles.iter().position(|h| *h == p)?,
                        _ => crate::spline::point_index(part, s.points, s.closed)?,
                    };
                    return Some((u[2 * k], u[2 * k + 1]));
                }
                if let Some(arc) = self.ellipse_kind(id) {
                    return match (arc, part) {
                        (_, Part::Center) => Some((u[0], u[1])),
                        (true, Part::Start) => Some((u[5], u[6])),
                        (true, Part::End) => Some((u[7], u[8])),
                        _ => None,
                    };
                }
                match (u.len(), part) {
                    (4, Part::Start) => Some((u[0], u[1])),
                    (4, Part::End) => Some((u[2], u[3])),
                    (3 | 7, Part::Center) => Some((u[0], u[1])),
                    (7, Part::Start) => Some((u[3], u[4])),
                    (7, Part::End) => Some((u[5], u[6])),
                    // A point element is a point whichever part names it.
                    (2, _) => Some((u[0], u[1])),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// The two points of a line or axis.
    pub(super) fn line(&self, r: &Ref) -> Option<(Point, Point)> {
        match r.geom {
            Geom::HAxis => Some((self.origin, self.x_dir)),
            Geom::VAxis => Some((self.origin, self.y_dir)),
            Geom::Element(id) if r.part == Part::Curve && self.is_line(id) => {
                let u = self.unknowns(id)?;
                Some(((u[0], u[1]), (u[2], u[3])))
            }
            _ => None,
        }
    }

    /// The centre and radius unknown of a circle or an arc (constraints on
    /// an arc's curve act on its circle).
    pub(super) fn circle(&self, r: &Ref) -> Option<(Point, ParamId)> {
        match r.geom {
            Geom::Element(id)
                if matches!(r.part, Part::Curve | Part::Center)
                    && self.spline(id).is_none()
                    && self.ellipse_kind(id).is_none() =>
            {
                let u = self.unknowns(id)?;
                matches!(u.len(), 3 | 7).then(|| ((u[0], u[1]), u[2]))
            }
            _ => None,
        }
    }

    /// The centre and the two ends of a circular arc's curve.
    pub(super) fn arc(&self, r: &Ref) -> Option<(Point, Point, Point)> {
        let id = r.element()?;
        if r.part != Part::Curve || self.spline(id).is_some() || self.ellipse_kind(id).is_some() {
            return None;
        }
        let u = self.unknowns(id)?;
        (u.len() == 7).then(|| ((u[0], u[1]), (u[3], u[4]), (u[5], u[6])))
    }

    /// All unknowns of a reference (for Fix): a point 2, a line 4, a circle 3,
    /// an arc 7.
    pub(super) fn all(&self, r: &Ref) -> Option<Vec<ParamId>> {
        if let Some(p) = self.point(r) {
            return Some(vec![p.0, p.1]);
        }
        match r.geom {
            Geom::Element(id) if r.part == Part::Curve => self.unknowns(id).map(<[_]>::to_vec),
            _ => None,
        }
    }

    pub(super) fn at(&self, p: Point) -> DVec2 {
        DVec2::new(self.sys.value(p.0), self.sys.value(p.1))
    }
}
