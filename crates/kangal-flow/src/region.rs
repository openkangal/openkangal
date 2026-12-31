// SPDX-License-Identifier: AGPL-3.0-or-later
//! The room the fluid has: walls given by their distance, planes that close
//! the openings, or a box around a part.

use crate::finer::Finer;
use crate::layers::Layers;
use crate::marks::Marks;
use glam::DVec3;
use std::collections::HashMap;

/// The walls, by the way to the nearest point of them.
pub trait Walls: Send + Sync {
    fn nearest(&self, p: DVec3) -> Nearest;
    /// A box around all walls.
    fn bounds(&self) -> (DVec3, DVec3);
}

/// The nearest point of the walls.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Nearest {
    /// Positive in the fluid, negative in the material.
    pub distance: f64,
    pub point: DVec3,
    /// The face it lies on.
    pub face: u32,
}

/// A plane that closes an opening of the part.
#[derive(Clone, Debug, PartialEq)]
pub struct Opening {
    pub id: u32,
    pub through: DVec3,
    /// Unit, out of the region.
    pub outward: DVec3,
    /// The rim as closed polygons in the plane; one inside another is a hole.
    pub rim: Vec<Vec<DVec3>>,
}

/// A wall the cells do not know of.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Thin {
    pub at: DVec3,
    /// How thick it is there, m; cells of this size know it.
    pub wall: f64,
    /// The size of the cells there, m.
    pub cell: f64,
}

/// Where the fluid is.
#[derive(Clone, Debug, PartialEq)]
pub enum Room {
    /// Inside a hollow part, closed by the openings.
    Inside(Vec<Opening>),
    /// In a box, around the part if there is one.
    Box {
        low: DVec3,
        high: DVec3,
        /// They may close passages of the part, such as the outlet of a
        /// housing.
        openings: Vec<Opening>,
        /// The flow repeats along x, y, z: what leaves on one side enters on
        /// the other.
        repeats: [bool; 3],
    },
    /// Part of a ring that repeats around the axis.
    Around(Around),
}

/// A part of a ring: one passage of a bladed wheel, whose flow is the same in
/// every other. The walls are those of the whole wheel (`Repeated`), and the cells
/// lie in rows around the axis, so that both ends fit.
///
/// Its inner and outer side are `Place::Side(0)` and `(1)`, the ends along the axis
/// `(4)` and `(5)`. The solid is not computed in it.
#[derive(Clone, Debug, PartialEq)]
pub struct Around {
    pub through: DVec3,
    /// Direction of the axis.
    pub axis: DVec3,
    /// Direction from the axis to where the angle begins.
    pub from: DVec3,
    /// How far around it reaches, rad.
    pub angle: f64,
    /// Inner and outer radius, m. Both may lie in the material of hub and casing.
    pub radius: [f64; 2],
    /// From where to where along the axis, counted from `through`, m.
    pub along: [f64; 2],
    pub openings: Vec<Opening>,
    /// The fluid is inside a hollow part that its openings close, not all that is in the ring:
    /// at the outer sides it has leaked.
    pub inside: bool,
}

/// A flat room: one cell thick between two planes square to x, y or z.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slab {
    /// 0 to 2.
    pub axis: usize,
    pub low: f64,
    pub high: f64,
}

/// How fine the cells are.
#[derive(Clone, Debug, PartialEq)]
pub struct Fineness {
    /// Size of a cell away from everything, m, along x, y and z; in a ring outwards,
    /// around at the outer radius, and along the axis.
    pub size: DVec3,
    /// How often cells at walls are halved.
    pub at_walls: u32,
    /// How often cells may be halved where a passage is narrow, so that
    /// `across` cells fit into it.
    pub in_gaps: u32,
    /// Cells across a narrow passage.
    pub across: u32,
    /// Boxes with cells halved this often.
    pub finer: Vec<(DVec3, DVec3, u32)>,
    /// Places with cells no larger than a size, m.
    pub within: Vec<Finer>,
    /// Cells at these faces of the walls are no larger than this, m.
    pub on_faces: HashMap<u32, f64>,
    /// Directions along which cells are never halved, for a flow that does not
    /// change along them.
    pub keep: [bool; 3],
    /// The room is only what lies in this slab. Its two sides are `Place::Side` of its axis;
    /// also where the fluid is inside a part.
    pub slab: Option<Slab>,
    /// Where a flow computed before wants smaller cells.
    pub marks: Marks,
    /// Compute the solid as well, for its heat.
    pub solid: bool,
    /// Flat cells along the walls. Not in a part of a ring, nor with the solid.
    pub layers: Option<Layers>,
    /// Refuses to make more cells than this.
    pub allowed: usize,
}

impl Fineness {
    pub fn even(size: f64) -> Fineness {
        Fineness {
            size: DVec3::splat(size),
            at_walls: 0,
            in_gaps: 0,
            across: 6,
            finer: Vec::new(),
            within: Vec::new(),
            on_faces: HashMap::new(),
            keep: [false; 3],
            slab: None,
            marks: Marks::default(),
            solid: false,
            layers: None,
            allowed: 2_000_000,
        }
    }
}
