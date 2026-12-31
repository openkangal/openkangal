// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sheet metal (docs/design/sheetmetal-core.md): plates of constant
//! thickness, walls on edges joined by cylindrical bends, and the exact flat
//! pattern.
//!
//! A sheet part is kept as records, not as faces: every wall is a planar
//! profile in its own plane, thickened by `T`, and every bend records the
//! wall it starts from, the edge, the wall it makes, its axis, `R`, `T`, `K`
//! and the angle the sheet turns. The folded solid is rebuilt from the
//! records (wall prisms and bend prisms, united), and so is the flat pattern
//! ([`flat`]), never from the solid's faces.
//!
//! Conventions:
//! - Every wall's material lies between heights `offset` and `offset + T`
//!   along its plane normal ([`SheetPart::offset`]); the first wall's plane is
//!   the plane the profile was drawn on, so `offset` is 0, `-T` or `-T/2` by
//!   the chosen material side.
//! - A wall on edge turns the sheet by `angle` (radians, in `(0, π)`; 90° is
//!   a wall standing square on its support) towards the `side` of the support
//!   wall's normal. Its height is measured along its outer face from the
//!   outer mould line, the line where the outer faces of both walls meet
//!   (the first height type). Both walls end at the tangent lines of the
//!   bend: the support is cut back by the setback `(R + T)·tan(angle / 2)`.
//! - Bend allowance `angle·(R + K·T)`, `K` measured from the inner face
//!   ([`KFactor`]).

#[cfg(test)]
mod answers_tests;
mod bead;
mod chain;
#[cfg(test)]
mod chain_tests;
mod closing;
#[cfg(test)]
mod closing_tests;
mod copies;
mod corners;
mod cut_over;
#[cfg(test)]
mod cut_over_tests;
mod cutout;
mod flange;
#[cfg(test)]
mod flange_tests;
mod flat;
mod formed;
#[cfg(test)]
mod formed_tests;
mod from_flat;
mod from_solid;
#[cfg(test)]
mod from_solid_tests;
mod joggle;
mod joined;
#[cfg(test)]
mod joined_tests;
mod limits;
#[cfg(test)]
mod limits_tests;
mod marks;
mod mirror;
mod opened;
mod outline;
mod part_way;
#[cfg(test)]
mod part_way_tests;
mod place;
#[cfg(test)]
mod place_tests;
mod pressed;
mod read_back;
mod rolled;
mod split;
mod stamp;
#[cfg(test)]
mod stamp_tests;
#[cfg(test)]
mod steps_tests;
#[cfg(test)]
mod tests;

pub use chain::{bent_line, line_bends, LineBend, LineBends};
pub use closing::{close_corner, corner_partner, open_corners, Closing};
pub use copies::{copy_cuts, cut_middle, CutCopy};
pub use corners::{
    corner_of, free_corners, shape_corners, Corner, CornerShape, Cornered, CORNER_SRC,
};
pub use cut_over::inside;
pub use cutout::{cutout, cutout_over_bends, Cut};
pub use flange::{roll_clears, tear_drop_gap, tear_drop_turn};
pub use flat::{FlatPattern, FlatRecord, Iso2};
pub use formed::{Formed, FormedLine};
pub use from_flat::{cutout_in_flat, flat_home, FlatHome};
pub use from_solid::{read_solid, solid_links, ReadError, ReadSpec, SolidLinks};
pub use joggle::{joggle_from_flat, joggle_run, joggle_straight, steepest_joggle};
pub use joined::{lies_in_a_wall, stand_plate, tab};
pub use limits::{BendLimits, BendRelief};
pub use marks::{engrave, Mark, MarkLine, MarkText};
pub use mirror::{mirror_sheet, Mirrored};
pub use outline::wall_outline;
pub use place::{turn_to, BendStart, Until};
pub use pressed::{Side, SideRun};
pub use read_back::{read_corner, square_openings};
pub use rolled::{cone, tube, ConeSpec, RollSize, TubeSpec};
pub use split::{bend_from_flat, BendLinePlace, BendLineSpec};
pub use stamp::{
    collar_hole, copy_stamps, rounded, stamp, stamp_middle, wall_under, Stamp, StampPlace,
    StampShape,
};

use crate::boolean::chart::{interior_uv, metric, FaceChart};
use crate::boolean::BooleanError;
use crate::brep::{FaceId, Solid};
use crate::check::{check_solid, Defect};
use crate::geom::Plane;
use crate::prism::prism;
use crate::profile::{
    arc_sweep, contains, find_loops, regions, Curve2, Loop, LoopKind, Region, Seg,
};
use crate::surface::Surface;
use crate::tol::{ANGULAR, LINEAR, PARAM};
use glam::{DVec2, DVec3};
use std::f64::consts::PI;

mod bend;
mod error;
mod params;
mod part;
mod plane_region;
mod plate;
mod transition;
mod wall;
mod wound;
pub use error::SheetError;
pub use params::{bend_allowance, BendSide, CornerRelief, KFactor, MaterialSide, SheetParams};
use plate::{outward, plate_records};
pub use plate::{plate, plate_from_curves};
pub use transition::{transition, TransitionSpec};
use wall::{convex_wall, walls_overlap};
pub use wall::{relief_of, wall_on_edge, RELIEF_SRC};

/// One wall: a planar profile thickened by `T`. Its outer loop's edges are
/// the edges walls can be put on ([`EdgeRef`]).
#[derive(Clone, Debug)]
pub struct Wall {
    pub plane: Plane,
    pub region: Region,
    /// The cutouts through the wall ([`cutout`]), in its plane coordinates.
    pub cuts: Vec<Cut>,
    /// What is pressed out of it ([`stamp()`]), in its plane coordinates.
    pub stamps: Vec<Stamp>,
    /// What is engraved or drawn on it ([`engrave`]), in its plane coordinates.
    pub marks: Vec<Mark>,
}

/// A straight edge of a wall: edge `edge` (from point `edge` to point
/// `edge + 1`) of the outer loop of wall `wall`. It stands for the wall's
/// side face along that edge and both of its long rims.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EdgeRef {
    pub wall: usize,
    pub edge: usize,
}

/// What a bend joins and how. The flat pattern is computed from these.
#[derive(Clone, Debug, PartialEq)]
pub struct BendRecord {
    /// The support wall and the edge of its outer loop the bend starts at.
    pub parent: usize,
    pub edge: usize,
    /// The wall the bend makes and the edge of its outer loop the bend ends
    /// at.
    pub child: usize,
    pub child_edge: usize,
    /// The support's edge after the cut back to the tangent line, in the
    /// support's plane coordinates (`[start, end]`, as its outer loop runs).
    pub edge_points: [DVec2; 2],
    /// A point of the bend axis (abreast of `edge_points[0]`) and its unit
    /// direction (along the edge).
    pub axis_origin: DVec3,
    pub axis_dir: DVec3,
    /// Inner radius `R`.
    pub radius: f64,
    /// Thickness `T`.
    pub thickness: f64,
    /// The K factor, resolved.
    pub k: f64,
    /// The angle the sheet turns, radians in `(0, π)`.
    pub angle: f64,
    /// The side of the support's normal the bend turns to (its inner side).
    pub side: BendSide,
    /// The cutouts that go on through the bend: the tags of the support's
    /// [`Wall::cuts`] that its strip loses too.
    pub cuts: Vec<usize>,
}

impl BendRecord {
    /// The radius of the neutral fibre, `R + K·T`.
    pub fn neutral_radius(&self) -> f64 {
        self.radius + self.k * self.thickness
    }

    /// The developed length of the bend, `angle·(R + K·T)`.
    pub fn allowance(&self) -> f64 {
        bend_allowance(self.angle, self.radius, self.thickness, self.k)
    }

    /// The length of the bend along its axis.
    pub fn length(&self) -> f64 {
        self.edge_points[0].distance(self.edge_points[1])
    }

    /// How far the support was cut back from the outer mould line:
    /// `(R + T)·tan(angle / 2)`.
    pub fn setback(&self) -> f64 {
        (self.radius + self.thickness) * (self.angle / 2.0).tan()
    }
}

/// A sheet metal part as records: walls (the first is the root) and the
/// bends joining them.
#[derive(Clone, Debug)]
pub struct SheetPart {
    pub params: SheetParams,
    /// The height of every wall's bottom face above its plane: the material
    /// of every wall lies in `offset..offset + T` along its plane normal.
    pub offset: f64,
    pub walls: Vec<Wall>,
    /// In the order they were made; `bends[i].child` was made by bend `i`.
    pub bends: Vec<BendRecord>,
    /// A form that is no walls and bends: its solid and the lines it is folded
    /// along. The one wall is then the sheet laid flat.
    pub formed: Option<std::sync::Arc<Formed>>,
}

/// The record a planar face of a folded sheet solid lies on
/// ([`SheetPart::planar_face_record`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SheetFace {
    /// A cap of wall `wall`: its bottom face (height `offset`, `top` false)
    /// or its top face (`offset + T`).
    Cap { wall: usize, top: bool },
    /// The side face along edge `edge` of loop `ring` of wall `wall` (ring 0
    /// is the outer loop, ring `k` hole `k - 1`).
    Side {
        wall: usize,
        ring: usize,
        edge: usize,
    },
    /// The end face of bend `bend` at the start (`end` 0) or the end (`end`
    /// 1) of its edge.
    BendEnd { bend: usize, end: usize },
    /// The face of a cutout: edge `edge` of loop `ring` of cut `cut` of wall
    /// `wall` (ring 0 is the outer loop of the cut's profile).
    Cut {
        wall: usize,
        cut: usize,
        ring: usize,
        edge: usize,
    },
}

/// A plate. [`Plate::solid`] passes [`check_solid`].
#[derive(Clone, Debug)]
pub struct Plate {
    pub part: SheetPart,
    pub solid: Solid,
}

/// What a wall on edge's height is measured from (height types).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HeightType {
    /// From the outer mould line (where the outer faces of both walls
    /// meet), along the new wall's outer face.
    #[default]
    OuterMould,
    /// From the inner mould line (where the inner faces meet), along the
    /// new wall's inner face.
    InnerMould,
    /// The straight part of the wall alone, from the bend's tangent line.
    Straight,
}

/// The inputs of a wall on edge with a bend.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WallOnEdgeSpec {
    pub edge: EdgeRef,
    /// The new wall's height, measured as `height_type` says.
    pub height: f64,
    pub height_type: HeightType,
    /// The gap between the edge and the new wall's outer face, measured
    /// normal to the wall, >= 0: the outer mould line moves out of the
    /// support by `clearance / sin(angle)`, and the support is cut back
    /// that much less (or grows when the gap exceeds the setback).
    pub clearance: f64,
    /// Invert Material Side: the wall's thickness lies outside the plane
    /// its outer face had (its inner face takes that place), so the wall
    /// moves out by `T`, the outer mould line by `T / sin(angle)`.
    pub invert: bool,
    /// The angle the sheet turns, radians in `(0, π)`.
    pub angle: f64,
    pub side: BendSide,
    /// The support keeps its length and the bend starts at the edge (a
    /// flange, a hem, a tear drop); otherwise the support is cut back to the
    /// tangent line (a wall on edge). A support kept whole may turn the
    /// sheet by 180 degrees and more.
    pub keep_support: bool,
    /// The bend's inner radius; `None` takes the parameters' radius.
    pub radius: Option<f64>,
    /// The bend's K factor; `None` takes the parameters' factor.
    pub k_factor: Option<KFactor>,
    /// How far the wall stays from the ends of the edge.
    pub limits: BendLimits,
    /// What lies at the edge the wall is made on.
    pub start: BendStart,
    /// How far the two ends of the wall lean from square to the edge, radians,
    /// at the start and at the end of it: more than 0 and the wall gets wider
    /// upwards.
    pub ends: [f64; 2],
    /// The wall goes up to this plane; `height` does not count then.
    pub until: Option<Until>,
    /// Nothing straight follows the bend: `height` does not count, and the
    /// wall it makes has no width ([`SheetPart::is_bare`]).
    pub bare: bool,
}

impl WallOnEdgeSpec {
    pub fn new(edge: EdgeRef, height: f64, angle: f64, side: BendSide) -> WallOnEdgeSpec {
        WallOnEdgeSpec {
            edge,
            height,
            height_type: HeightType::OuterMould,
            clearance: 0.0,
            invert: false,
            angle,
            side,
            keep_support: false,
            radius: None,
            k_factor: None,
            limits: BendLimits::default(),
            start: BendStart::Mould,
            ends: [0.0; 2],
            until: None,
            bare: false,
        }
    }

    pub fn with_limits(mut self, limits: BendLimits) -> WallOnEdgeSpec {
        self.limits = limits;
        self
    }

    pub fn with_start(mut self, start: BendStart) -> WallOnEdgeSpec {
        self.start = start;
        self
    }

    pub fn with_ends(mut self, ends: [f64; 2]) -> WallOnEdgeSpec {
        self.ends = ends;
        self
    }

    pub fn up_to(mut self, until: Option<Until>) -> WallOnEdgeSpec {
        self.until = until;
        self
    }

    pub fn with_height_type(mut self, height_type: HeightType) -> WallOnEdgeSpec {
        self.height_type = height_type;
        self
    }

    pub fn with_clearance(mut self, clearance: f64) -> WallOnEdgeSpec {
        self.clearance = clearance;
        self
    }

    pub fn inverted(mut self, invert: bool) -> WallOnEdgeSpec {
        self.invert = invert;
        self
    }

    pub fn keeping_support(mut self) -> WallOnEdgeSpec {
        self.keep_support = true;
        self
    }

    /// The sheet ends where the bend does.
    pub fn bare(mut self) -> WallOnEdgeSpec {
        self.bare = true;
        self
    }

    pub fn with_radius(mut self, radius: f64) -> WallOnEdgeSpec {
        self.radius = Some(radius);
        self
    }

    pub fn with_k_factor(mut self, k_factor: KFactor) -> WallOnEdgeSpec {
        self.k_factor = Some(k_factor);
        self
    }

    pub fn validate(&self) -> Result<(), SheetError> {
        if !(self.bare || self.height.is_finite() && self.height > LINEAR) {
            return Err(SheetError::BadValue(
                "the wall height must be greater than 0",
            ));
        }
        if !self.angle.is_finite() || self.angle <= ANGULAR {
            return Err(SheetError::BadValue(
                "the bend angle must be greater than 0 (a wall in line with its support needs no bend)",
            ));
        }
        if self.keep_support {
            // A bare one may close to a ring.
            let most = if self.bare {
                2.0 * PI
            } else {
                2.0 * PI - ANGULAR
            };
            if self.angle > most {
                return Err(SheetError::BadValue(
                    "the bend angle must be less than 360 degrees",
                ));
            }
            if self.angle >= PI - ANGULAR && self.height_type != HeightType::Straight {
                return Err(SheetError::BadValue(
                    "a wall folded back is measured from the bend, not from a mould line",
                ));
            }
        } else if self.angle >= PI - ANGULAR {
            return Err(SheetError::BadValue(
                "the bend angle must be less than 180 degrees (folding the sheet onto itself is a hem)",
            ));
        }
        if let Some(r) = self.radius {
            if !(r.is_finite() && r > LINEAR) {
                return Err(SheetError::BadValue(
                    "the bend radius must be greater than 0",
                ));
            }
        }
        if !(self.clearance.is_finite() && self.clearance >= 0.0) {
            return Err(SheetError::BadValue("the clearance cannot be negative"));
        }
        if let Some(k) = self.k_factor {
            k.validate()?;
        }
        self.validate_shape()?;
        self.limits.validate()
    }

    /// How far the clearance and an inverted material side move the outer
    /// mould line out, in the support's plane.
    fn shift(&self, thickness: f64) -> f64 {
        let gap = self.clearance + if self.invert { thickness } else { 0.0 };
        gap / self.angle.sin()
    }
}

/// A wall on edge. [`WallOnEdge::solid`] passes [`check_solid`].
#[derive(Clone, Debug)]
pub struct WallOnEdge {
    pub part: SheetPart,
    pub solid: Solid,
    pub bend: BendRecord,
}

/// The cross-section frame of a bend: points are
/// `origin + e·t + s·S + z·N` with `s` across the edge (outwards from the
/// support, 0 at the support's cut-back edge) and `z` along the support's
/// normal.
#[derive(Clone, Copy, Debug)]
pub(crate) struct BendFrame {
    origin: DVec3,
    s: DVec3,
    n: DVec3,
    e: DVec3,
    /// The axis height `z` (the axis lies at `s = 0`).
    za: f64,
    sgn: f64,
    radius: f64,
    thickness: f64,
    angle: f64,
    offset: f64,
    length: f64,
}
