// SPDX-License-Identifier: AGPL-3.0-or-later
//! A crack in a wall as the hand formulas see it: a shape, two sizes and the
//! wall around it (docs/design/cracks.md, "Shapes").

use crate::error::CrackError;

/// Where a crack sits and what its front looks like.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shape {
    /// Half an ellipse at the face of a wall.
    #[default]
    Surface,
    /// A quarter of an ellipse at an edge of a wall.
    Corner,
    /// A whole ellipse in the middle of a wall.
    Embedded,
    /// A quarter of an ellipse where a hole meets the face.
    HoleCorner,
    /// Half an ellipse in the bore of a hole, half way through the wall.
    HoleSurface,
    /// Straight through the wall, both ends inside its width.
    Through,
    /// Straight through the wall from one side of its width.
    Edge,
    /// Straight through the wall from the bore of a hole.
    HoleThrough,
}

impl Shape {
    pub const ALL: [Shape; 8] = [
        Shape::Surface,
        Shape::Corner,
        Shape::Embedded,
        Shape::HoleCorner,
        Shape::HoleSurface,
        Shape::Through,
        Shape::Edge,
        Shape::HoleThrough,
    ];

    /// Is its front an ellipse or a part of one? Else it is straight.
    pub fn is_curved(self) -> bool {
        !matches!(self, Shape::Through | Shape::Edge | Shape::HoleThrough)
    }

    pub fn is_at_hole(self) -> bool {
        matches!(
            self,
            Shape::HoleCorner | Shape::HoleSurface | Shape::HoleThrough
        )
    }

    /// What it becomes once it has grown through the wall.
    pub fn through(self) -> Shape {
        match self {
            Shape::Surface | Shape::Embedded | Shape::Through => Shape::Through,
            Shape::Corner | Shape::Edge => Shape::Edge,
            Shape::HoleCorner | Shape::HoleSurface | Shape::HoleThrough => Shape::HoleThrough,
        }
    }
}

/// A crack square to the stress that opens it. Lengths in mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crack {
    pub shape: Shape,
    /// How far it reaches into the wall; of one inside the wall or in a bore
    /// the half of its size across the wall. Not read of a straight one.
    pub depth: f64,
    /// Along the wall: half the length of one that ends inside the width on
    /// both sides, else the whole length from the edge or the bore.
    pub length: f64,
    /// Of one at a hole: is there the same one on the other side?
    pub both_sides: bool,
}

impl Crack {
    pub fn new(shape: Shape, depth: f64, length: f64) -> Crack {
        Crack {
            shape,
            depth,
            length,
            both_sides: false,
        }
    }

    /// The same crack, `times` as large.
    pub fn scaled(&self, times: f64) -> Crack {
        Crack {
            depth: times * self.depth,
            length: times * self.length,
            ..*self
        }
    }

    /// The area that no longer carries, mm².
    pub fn area(&self, wall: &Wall) -> f64 {
        let ellipse = std::f64::consts::PI * self.depth * self.length;
        let one = match self.shape {
            Shape::Surface | Shape::HoleSurface => ellipse / 2.0,
            Shape::Corner | Shape::HoleCorner => ellipse / 4.0,
            Shape::Embedded => ellipse,
            Shape::Through => 2.0 * self.length * wall.thickness,
            Shape::Edge | Shape::HoleThrough => self.length * wall.thickness,
        };
        if self.shape.is_at_hole() && self.both_sides {
            2.0 * one
        } else {
            one
        }
    }
}

/// The wall a crack sits in, mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wall {
    pub thickness: f64,
    /// The whole width across the load, with the crack or the hole in its
    /// middle; a crack at an edge starts at one side of it.
    pub width: f64,
    /// The radius of the hole a crack starts from; not read by the others.
    pub hole: f64,
}

impl Wall {
    /// The part of the thickness that counts as `t` in the formulas: half of
    /// it for a crack in the middle.
    pub(crate) fn reach(&self, shape: Shape) -> f64 {
        match shape {
            Shape::Embedded | Shape::HoleSurface => self.thickness / 2.0,
            _ => self.thickness,
        }
    }

    /// How long a crack can be until the width is gone, measured as
    /// [`Crack::length`].
    pub(crate) fn room(&self, shape: Shape) -> f64 {
        match shape {
            Shape::Corner | Shape::Edge => self.width,
            s if s.is_at_hole() => self.width / 2.0 - self.hole,
            _ => self.width / 2.0,
        }
    }
}

/// Do `crack` and `wall` make a case?
pub(crate) fn check(crack: &Crack, wall: &Wall) -> Result<(), CrackError> {
    let sound = |v: f64| v.is_finite() && v > 0.0;
    if !sound(wall.thickness) || !sound(wall.width) {
        return Err(CrackError::Input("the thickness and width of the wall"));
    }
    if crack.shape.is_at_hole() && !(sound(wall.hole) && 2.0 * wall.hole < wall.width) {
        return Err(CrackError::Input("the radius of the hole"));
    }
    if !sound(crack.length) || (crack.shape.is_curved() && !sound(crack.depth)) {
        return Err(CrackError::Input("the size of the crack"));
    }
    if crack.length >= wall.room(crack.shape) {
        return Err(CrackError::TooLong);
    }
    let reach = wall.reach(crack.shape);
    if crack.shape.is_curved() && crack.depth > reach * (1.0 + 1e-9) {
        return Err(CrackError::TooDeep);
    }
    Ok(())
}
