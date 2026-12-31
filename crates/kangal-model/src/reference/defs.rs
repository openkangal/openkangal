// SPDX-License-Identifier: AGPL-3.0-or-later
//! The stored definitions of points, lines and planes and what they refer to
//! (docs/design/features.md §16).

use super::{CurveMeasure, LineLength, INFINITE_LINE_REACH};
use crate::doc::Reference;
use serde::{Deserialize, Serialize};

/// The Point Definition types.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum PointDef {
    /// X, Y, Z from the origin or from a reference point.
    Coordinates {
        x: f64,
        y: f64,
        z: f64,
        reference: Option<Reference>,
    },
    /// On a straight or circular edge, a reference line or a sketch line.
    OnCurve {
        curve: Reference,
        measure: CurveMeasure,
        distance: f64,
        ratio: f64,
        /// Measured from the curve's end instead of its start.
        reversed: bool,
    },
    /// On a plane or planar face: H and V along the plane's axes, from the
    /// projection of the origin or of a reference point.
    OnPlane {
        plane: Reference,
        h: f64,
        v: f64,
        reference: Option<Reference>,
    },
    /// The centre of a circular edge, a sketch circle or arc, a cylindrical
    /// face (its frame's origin on the axis) or a spherical face.
    Center { element: Reference },
    /// Between two points: `first + ratio * (second - first)` (from the
    /// second when reversed).
    Between {
        first: Reference,
        second: Reference,
        ratio: f64,
        reversed: bool,
    },
    /// Tangent on curve: the point of a circle or arc where the tangent is
    /// parallel to a direction. A circle has two such points, opposite each
    /// other; `other` takes the second (Next solution). On an arc only
    /// those within it count.
    TangentOnCurve {
        curve: Reference,
        direction: Reference,
        other: bool,
    },
    /// On surface: on a plane or a face, `distance` from a reference point (its
    /// projection onto the surface; `None`: the origin's) along a direction
    /// (projected onto the surface's tangent plane; `None`: the plane's or the
    /// tangent plane's x axis). On a curved face the moved point is projected
    /// back onto the surface.
    OnSurface {
        surface: Reference,
        direction: Option<Reference>,
        distance: f64,
        reference: Option<Reference>,
        /// `Some`: straight over the face instead, first by `distance` along
        /// the direction, then by this square to it, to the left seen from the
        /// surface's normal.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        across: Option<f64>,
    },
    /// An explicit copy: geometry of another component taken while the part was
    /// edited in context (an external reference, in-context.md), with the link
    /// that finds its source again (`None`: isolated, a datum that keeps where
    /// it is).
    Explicit {
        at: [f64; 3],
        link: Option<crate::in_context::Link>,
    },
    /// The centre of area of a face, or with `whole` the centre of mass of
    /// the body it belongs to, as it is at this point of the part.
    Middle {
        face: Reference,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        whole: bool,
    },
    /// The point of `first` nearest to `second`.
    Nearest { first: Reference, second: Reference },
}

/// The Line Definition types. A line's two ends follow from the
/// definition; its length type can make it infinite on one side or both
/// (reaching [`INFINITE_LINE_REACH`]).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum LineDef {
    /// From the first point to the second, extended by `start` before the
    /// first and by `end` after the second.
    PointPoint {
        first: Reference,
        second: Reference,
        start: f64,
        end: f64,
        /// Length type: an infinite side does not use its length.
        #[serde(default, skip_serializing_if = "LineLength::is_default")]
        length: LineLength,
        /// Mirrored extent: the start goes as far as the end, the other way.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        mirrored: bool,
    },
    /// Through a point along a direction (a line, an edge, a plane's normal
    /// or an axis), from `point + start * d` to `point + end * d`.
    PointDirection {
        point: Reference,
        direction: Reference,
        start: f64,
        end: f64,
        /// Length type: an infinite side does not use its length.
        #[serde(default, skip_serializing_if = "LineLength::is_default")]
        length: LineLength,
        /// Mirrored extent: the start goes as far as the end, the other way.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        mirrored: bool,
        reversed: bool,
    },
    /// Through a point along the normal of a plane or planar face.
    Normal {
        point: Reference,
        surface: Reference,
        start: f64,
        end: f64,
        /// Length type: an infinite side does not use its length.
        #[serde(default, skip_serializing_if = "LineLength::is_default")]
        length: LineLength,
        /// Mirrored extent: the start goes as far as the end, the other way.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        mirrored: bool,
        reversed: bool,
    },
    /// Angle/Normal to curve: through the point's projection onto a straight or
    /// circular curve, at `angle` to the curve's tangent there, turned
    /// right-handed about the support's normal (a plane or planar face; `None`:
    /// the plane of a circle or arc; a straight curve needs one). 90 degrees is
    /// the normal to the curve.
    AngleToCurve {
        curve: Reference,
        support: Option<Reference>,
        point: Reference,
        angle: f64,
        start: f64,
        end: f64,
        /// Length type: an infinite side does not use its length.
        #[serde(default, skip_serializing_if = "LineLength::is_default")]
        length: LineLength,
        /// Mirrored extent: the start goes as far as the end, the other way.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        mirrored: bool,
        reversed: bool,
    },
    /// Tangent to curve, mono-tangent: along the curve's tangent at the point's
    /// projection onto it.
    TangentToCurve {
        curve: Reference,
        point: Reference,
        start: f64,
        end: f64,
        /// Length type: an infinite side does not use its length.
        #[serde(default, skip_serializing_if = "LineLength::is_default")]
        length: LineLength,
        /// Mirrored extent: the start goes as far as the end, the other way.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        mirrored: bool,
        reversed: bool,
    },
    /// Bi-tangent: touches two circles or arcs, or one of them and goes through
    /// a point; from its place on the first to that on the second, extended as
    /// Point-Point.
    Bitangent {
        first: Reference,
        second: Reference,
        /// Which of the up to four lines, from 1: with both on one side of
        /// the line first, then those between them.
        solution: u32,
        start: f64,
        end: f64,
        /// Length type: an infinite side does not use its length.
        #[serde(default, skip_serializing_if = "LineLength::is_default")]
        length: LineLength,
        /// Mirrored extent: the start goes as far as the end, the other way.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        mirrored: bool,
    },
    /// Bisecting: along the bisector of two lines, through a point (`None`:
    /// where the lines meet; for parallel lines, midway between them). Solution
    /// 1 bisects the angle between the two directions, `other` (solution 2) its
    /// supplement.
    Bisecting {
        first: Reference,
        second: Reference,
        point: Option<Reference>,
        other: bool,
        start: f64,
        end: f64,
        /// Length type: an infinite side does not use its length.
        #[serde(default, skip_serializing_if = "LineLength::is_default")]
        length: LineLength,
        /// Mirrored extent: the start goes as far as the end, the other way.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        mirrored: bool,
        reversed: bool,
    },
    /// An explicit copy: geometry of another component taken while the part was
    /// edited in context (an external reference, in-context.md), with the link
    /// that finds its source again (`None`: isolated, a datum that keeps where
    /// it is).
    Explicit {
        start: [f64; 3],
        end: [f64; 3],
        link: Option<crate::in_context::Link>,
    },
}

impl LineDef {
    /// The start and end lengths, the length type and the mirrored flag of
    /// a line that has them (all but an explicit copy).
    fn extent_mut(&mut self) -> Option<(&mut f64, &mut f64, &mut LineLength, &mut bool)> {
        match self {
            LineDef::PointPoint {
                start,
                end,
                length,
                mirrored,
                ..
            }
            | LineDef::PointDirection {
                start,
                end,
                length,
                mirrored,
                ..
            }
            | LineDef::Normal {
                start,
                end,
                length,
                mirrored,
                ..
            }
            | LineDef::AngleToCurve {
                start,
                end,
                length,
                mirrored,
                ..
            }
            | LineDef::TangentToCurve {
                start,
                end,
                length,
                mirrored,
                ..
            }
            | LineDef::Bitangent {
                start,
                end,
                length,
                mirrored,
                ..
            }
            | LineDef::Bisecting {
                start,
                end,
                length,
                mirrored,
                ..
            } => Some((start, end, length, mirrored)),
            LineDef::Explicit { .. } => None,
        }
    }

    /// The length type and the mirrored flag (an explicit copy: finite).
    pub fn extent(&self) -> (LineLength, bool) {
        let mut d = self.clone();
        d.extent_mut()
            .map_or((LineLength::Length, false), |(_, _, l, m)| (*l, *m))
    }

    /// Sets the length type and the mirrored flag (an explicit copy has
    /// neither).
    pub fn set_extent(&mut self, length: LineLength, mirrored: bool) {
        if let Some((_, _, l, m)) = self.extent_mut() {
            (*l, *m) = (length, mirrored);
        }
    }

    /// The definition with its length type and mirrored extent folded into
    /// the start and end lengths, as the line is resolved: mirrored, the
    /// start goes as far as the end the other way (Point-Point: as far
    /// before the first point as the end goes after the second); an
    /// infinite side reaches [`INFINITE_LINE_REACH`], its length unused.
    pub fn extended(&self) -> LineDef {
        let mut d = self.clone();
        let pp = matches!(d, LineDef::PointPoint { .. } | LineDef::Bitangent { .. });
        if let Some((start, end, length, mirrored)) = d.extent_mut() {
            if *mirrored {
                *start = if pp { *end } else { -*end };
            }
            let r = INFINITE_LINE_REACH;
            if matches!(length, LineLength::Infinite | LineLength::InfiniteStart) {
                *start = if pp { r } else { -r };
            }
            if matches!(length, LineLength::Infinite | LineLength::InfiniteEnd) {
                *end = r;
            }
        }
        d
    }
}

/// The Plane Definition types. Planes Between makes `Between` planes
/// (docs/design/gsd-options-3.md).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum PlaneDef {
    /// A plane or planar face moved along its normal (against it when
    /// reversed).
    Offset {
        plane: Reference,
        offset: f64,
        reversed: bool,
    },
    /// Parallel to a plane, through a point.
    ParallelThroughPoint { plane: Reference, point: Reference },
    /// Through a rotation axis, at an angle to a reference plane (0: parallel
    /// to it).
    Angle {
        axis: Reference,
        plane: Reference,
        angle: f64,
    },
    /// Through three points.
    ThreePoints {
        first: Reference,
        second: Reference,
        third: Reference,
    },
    /// Through the first line, parallel to the second (through both when
    /// they are coplanar).
    TwoLines { first: Reference, second: Reference },
    /// Through a point and a line.
    PointLine { point: Reference, line: Reference },
    /// Tangent to a surface at the point's projection onto it: the normal is
    /// the face's outward normal there; on a planar face or a plane, the plane
    /// itself through the projected point.
    Tangent {
        surface: Reference,
        point: Reference,
    },
    /// Normal to curve: through the point's projection onto a straight or
    /// circular curve (`None`: the curve's middle), normal to the tangent
    /// there.
    NormalToCurve {
        curve: Reference,
        point: Option<Reference>,
    },
    /// Equation: `a x + b y + c z = d`; its origin is the projection of the
    /// point (`None`: of the model origin).
    Equation {
        a: f64,
        b: f64,
        c: f64,
        d: f64,
        point: Option<Reference>,
    },
    /// Mean through points: the least-squares plane of three or more points,
    /// through their centroid.
    MeanThroughPoints { points: Vec<Reference> },
    /// Through planar curve: the plane a planar curve lies in (a sketch, a
    /// circle or arc, a wire of a geometrical set).
    ThroughCurve { curve: Reference },
    /// Between: the plane at `ratio` of the way from the first plane to the
    /// second (0: the first, 1: the second). Parallel planes give a parallel
    /// plane at that share of the distance; planes at an angle a plane through
    /// their common line at that share of the angle (the sector their normals,
    /// turned to agree, open).
    Between {
        first: Reference,
        second: Reference,
        ratio: f64,
    },
    /// An explicit copy: geometry of another component taken while the part was
    /// edited in context (an external reference, in-context.md), with the link
    /// that finds its source again (`None`: isolated, a datum that keeps where
    /// it is).
    Explicit {
        origin: [f64; 3],
        x: [f64; 3],
        y: [f64; 3],
        link: Option<crate::in_context::Link>,
    },
}

impl PointDef {
    pub fn references(&self) -> Vec<&Reference> {
        match self {
            PointDef::Coordinates { reference, .. } => reference.iter().collect(),
            PointDef::OnCurve { curve, .. } => vec![curve],
            PointDef::OnPlane {
                plane, reference, ..
            } => std::iter::once(plane).chain(reference.iter()).collect(),
            PointDef::Center { element } => vec![element],
            PointDef::Middle { face, .. } => vec![face],
            PointDef::Between { first, second, .. } | PointDef::Nearest { first, second } => {
                vec![first, second]
            }
            PointDef::TangentOnCurve {
                curve, direction, ..
            } => vec![curve, direction],
            PointDef::OnSurface {
                surface,
                direction,
                reference,
                ..
            } => std::iter::once(surface)
                .chain(direction.iter())
                .chain(reference.iter())
                .collect(),
            PointDef::Explicit { .. } => Vec::new(),
        }
    }

    pub fn references_mut(&mut self) -> Vec<&mut Reference> {
        match self {
            PointDef::Coordinates { reference, .. } => reference.iter_mut().collect(),
            PointDef::OnCurve { curve, .. } => vec![curve],
            PointDef::OnPlane {
                plane, reference, ..
            } => std::iter::once(plane).chain(reference.iter_mut()).collect(),
            PointDef::Center { element } => vec![element],
            PointDef::Middle { face, .. } => vec![face],
            PointDef::Between { first, second, .. } | PointDef::Nearest { first, second } => {
                vec![first, second]
            }
            PointDef::TangentOnCurve {
                curve, direction, ..
            } => vec![curve, direction],
            PointDef::OnSurface {
                surface,
                direction,
                reference,
                ..
            } => std::iter::once(surface)
                .chain(direction.iter_mut())
                .chain(reference.iter_mut())
                .collect(),
            PointDef::Explicit { .. } => Vec::new(),
        }
    }
}

impl LineDef {
    pub fn references(&self) -> Vec<&Reference> {
        match self {
            LineDef::PointPoint { first, second, .. }
            | LineDef::Bitangent { first, second, .. } => {
                vec![first, second]
            }
            LineDef::PointDirection {
                point, direction, ..
            } => vec![point, direction],
            LineDef::Normal { point, surface, .. } => vec![point, surface],
            LineDef::AngleToCurve {
                curve,
                support,
                point,
                ..
            } => std::iter::once(curve)
                .chain(support.iter())
                .chain([point])
                .collect(),
            LineDef::TangentToCurve { curve, point, .. } => vec![curve, point],
            LineDef::Bisecting {
                first,
                second,
                point,
                ..
            } => [first, second].into_iter().chain(point.iter()).collect(),
            LineDef::Explicit { .. } => Vec::new(),
        }
    }

    pub fn references_mut(&mut self) -> Vec<&mut Reference> {
        match self {
            LineDef::PointPoint { first, second, .. }
            | LineDef::Bitangent { first, second, .. } => {
                vec![first, second]
            }
            LineDef::PointDirection {
                point, direction, ..
            } => vec![point, direction],
            LineDef::Normal { point, surface, .. } => vec![point, surface],
            LineDef::AngleToCurve {
                curve,
                support,
                point,
                ..
            } => std::iter::once(curve)
                .chain(support.iter_mut())
                .chain([point])
                .collect(),
            LineDef::TangentToCurve { curve, point, .. } => vec![curve, point],
            LineDef::Bisecting {
                first,
                second,
                point,
                ..
            } => [first, second]
                .into_iter()
                .chain(point.iter_mut())
                .collect(),
            LineDef::Explicit { .. } => Vec::new(),
        }
    }
}

impl PlaneDef {
    pub fn references(&self) -> Vec<&Reference> {
        match self {
            PlaneDef::ThroughCurve { curve } => vec![curve],
            PlaneDef::Offset { plane, .. } => vec![plane],
            PlaneDef::ParallelThroughPoint { plane, point } => vec![plane, point],
            PlaneDef::Angle { axis, plane, .. } => vec![axis, plane],
            PlaneDef::ThreePoints {
                first,
                second,
                third,
            } => vec![first, second, third],
            PlaneDef::TwoLines { first, second } => vec![first, second],
            PlaneDef::PointLine { point, line } => vec![point, line],
            PlaneDef::Tangent { surface, point } => vec![surface, point],
            PlaneDef::NormalToCurve { curve, point } => {
                std::iter::once(curve).chain(point.iter()).collect()
            }
            PlaneDef::Equation { point, .. } => point.iter().collect(),
            PlaneDef::MeanThroughPoints { points } => points.iter().collect(),
            PlaneDef::Between { first, second, .. } => vec![first, second],
            PlaneDef::Explicit { .. } => Vec::new(),
        }
    }

    /// The plane whose axes this plane takes as they are (an offset or a
    /// parallel copy, or a plane "tangent" to a plane); `None` when the
    /// definition builds its own axes (Angle: the rotation axis; Three
    /// points, Two lines, Point and line: the first direction; Tangent to
    /// a curved face: the surface's axis).
    pub fn axes_from(&self) -> Option<&Reference> {
        match self {
            PlaneDef::Offset { plane, .. } | PlaneDef::ParallelThroughPoint { plane, .. } => {
                Some(plane)
            }
            PlaneDef::Tangent {
                surface: surface @ Reference::Plane(_),
                ..
            } => Some(surface),
            _ => None,
        }
    }

    pub fn references_mut(&mut self) -> Vec<&mut Reference> {
        match self {
            PlaneDef::ThroughCurve { curve } => vec![curve],
            PlaneDef::Offset { plane, .. } => vec![plane],
            PlaneDef::ParallelThroughPoint { plane, point } => vec![plane, point],
            PlaneDef::Angle { axis, plane, .. } => vec![axis, plane],
            PlaneDef::ThreePoints {
                first,
                second,
                third,
            } => vec![first, second, third],
            PlaneDef::TwoLines { first, second } => vec![first, second],
            PlaneDef::PointLine { point, line } => vec![point, line],
            PlaneDef::Tangent { surface, point } => vec![surface, point],
            PlaneDef::NormalToCurve { curve, point } => {
                std::iter::once(curve).chain(point.iter_mut()).collect()
            }
            PlaneDef::Equation { point, .. } => point.iter_mut().collect(),
            PlaneDef::MeanThroughPoints { points } => points.iter_mut().collect(),
            PlaneDef::Between { first, second, .. } => vec![first, second],
            PlaneDef::Explicit { .. } => Vec::new(),
        }
    }
}
