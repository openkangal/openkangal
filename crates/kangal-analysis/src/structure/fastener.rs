// SPDX-License-Identifier: AGPL-3.0-or-later
//! Joints that stand for a part of their own: welds, connectors with a
//! motion for each direction, and springs between two places
//! (docs/design/analysis-bodies.md, "Welds and connectors").

use super::BodyFace;
use crate::Material;
use glam::DVec3;

/// A weld between faces of two bodies. It holds beside its line or its spots
/// only; what else touches is a joint between faces of its own.
#[derive(Clone, Debug, PartialEq)]
pub struct Weld {
    /// The plate the weld lies on, and the part welded to it.
    pub ends: [Vec<BodyFace>; 2],
    pub shape: WeldShape,
    pub material: Material,
}

#[derive(Clone, Debug, PartialEq)]
pub enum WeldShape {
    /// In the corner between two faces, along `path`: the edge where they
    /// meet, as a line of points.
    Fillet {
        path: Vec<DVec3>,
        /// The height of its triangle, mm.
        throat: f64,
    },
    /// Between the ends of two plates, along `path` in the middle of the
    /// throat. `out` leaves the plates, at each point of the path: it turns
    /// round the end of a tube.
    Butt {
        path: Vec<DVec3>,
        throat: f64,
        out: Vec<DVec3>,
    },
    /// Round spots between two sheets, at these places.
    Spots { places: Vec<DVec3>, diameter: f64 },
}

impl WeldShape {
    /// The places the weld is given by.
    pub fn places(&self) -> &[DVec3] {
        match self {
            WeldShape::Fillet { path, .. } | WeldShape::Butt { path, .. } => path,
            WeldShape::Spots { places, .. } => places,
        }
    }
}

/// What a connector does with one of its six motions.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Motion {
    #[default]
    Free,
    /// It cannot move.
    Held,
    /// It is moved by this much, mm or rad.
    Driven(f64),
    /// It gives way: N/mm or N·mm/rad.
    Elastic(f64),
}

/// A connector between the middles of two groups of faces, or a group and
/// the ground: a bushing, or a joint of a mechanism.
#[derive(Clone, Debug, PartialEq)]
pub struct Connector {
    /// An empty second group is the ground.
    pub ends: [Vec<BodyFace>; 2],
    /// Where it turns; `None`: in the middle of the faces.
    pub at: Option<DVec3>,
    /// The direction of its first axis. The other two stand square to it,
    /// the second one as near to `side` as it can.
    pub axis: DVec3,
    pub side: Option<DVec3>,
    /// Along the three axes, then about them.
    pub motions: [Motion; 6],
    /// The faces move with it as one stiff piece; else they stay free to
    /// deform and their mean motion counts.
    pub rigid: bool,
    /// It holds on to what of its faces lies this near to the line through
    /// its place along its third axis, mm; `None`: to all of them.
    pub within: Option<f64>,
}

impl Connector {
    fn holding(ends: [Vec<BodyFace>; 2], axis: DVec3, held: [bool; 6]) -> Connector {
        Connector {
            ends,
            at: None,
            axis,
            side: None,
            motions: held.map(|h| if h { Motion::Held } else { Motion::Free }),
            rigid: false,
            within: None,
        }
    }

    /// Turns about `axis` only.
    pub fn hinge(ends: [Vec<BodyFace>; 2], axis: DVec3) -> Connector {
        Self::holding(ends, axis, [true, true, true, false, true, true])
    }

    /// Turns in every direction.
    pub fn ball(ends: [Vec<BodyFace>; 2]) -> Connector {
        Self::holding(ends, DVec3::X, [true, true, true, false, false, false])
    }

    /// Slides along `axis` only.
    pub fn slider(ends: [Vec<BodyFace>; 2], axis: DVec3) -> Connector {
        Self::holding(ends, axis, [false, true, true, true, true, true])
    }

    /// Slides along `axis` and turns about it.
    pub fn sleeve(ends: [Vec<BodyFace>; 2], axis: DVec3) -> Connector {
        Self::holding(ends, axis, [false, true, true, false, true, true])
    }

    /// Its three axes; `None` when `axis` has no direction.
    pub fn axes(&self) -> Option<[DVec3; 3]> {
        let first = self.axis.try_normalize()?;
        let wanted = |d: DVec3| d.reject_from_normalized(first).try_normalize();
        let second = (self.side.and_then(wanted)).unwrap_or_else(|| first.any_orthonormal_vector());
        Some([first, second, first.cross(second)])
    }
}

/// A spring between the middles of two groups of faces that lie apart. It
/// pulls and pushes along the line between them only.
#[derive(Clone, Debug, PartialEq)]
pub struct Strut {
    pub ends: [Vec<BodyFace>; 2],
    /// N/mm.
    pub stiffness: f64,
    /// How hard it pulls before any load acts, N; negative: it pushes.
    pub tension: f64,
}

/// What passes through one piece of a seam, or through a spot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WeldPiece {
    pub at: DVec3,
    /// Unit vectors: along the seam (of a spot any direction in the sheet),
    /// and out of the first part. Of a fillet `along × normal` points to the
    /// part welded on, whichever way its path was drawn.
    pub along: DVec3,
    pub normal: DVec3,
    /// Of a seam; 0 for a spot.
    pub length: f64,
    /// On the first part: N/mm along a seam, N for a spot.
    pub force: DVec3,
    /// The moment about the seam, N·mm/mm, averaged along it (see
    /// [`WeldResult::averaged_over`]); of a spot the size of that which
    /// bends it, N·mm.
    pub bending: f64,
}

/// A weld under the loads.
#[derive(Clone, Debug, PartialEq)]
pub struct WeldResult {
    /// The number of the joint.
    pub joint: usize,
    pub pieces: Vec<WeldPiece>,
    /// The length along the seam over which the bending is averaged, mm: one
    /// element to either side. `None` for spots.
    pub averaged_over: Option<f64>,
}

/// A connector or a strut under the loads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ConnectorResult {
    pub joint: usize,
    pub at: DVec3,
    pub axes: [DVec3; 3],
    /// How the second side moved against the first, mm and rad along and
    /// about the axes.
    pub motion: [f64; 6],
    /// Force and moment on the first side, N and N·mm.
    pub force: [f64; 6],
}

/// A layer of glue under the loads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlueResult {
    pub joint: usize,
    /// The area that still holds and the one that let go, mm².
    pub holds: f64,
    pub gone: f64,
    /// How much of its strength it uses where it holds.
    pub used: f64,
}

/// What joints carry besides their resultants.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fastened {
    pub welds: Vec<WeldResult>,
    pub connectors: Vec<ConnectorResult>,
    pub glue: Vec<GlueResult>,
}
