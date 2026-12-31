// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bent tubes (docs/design/manufacturability.md, "Tube"): a body is read as a
//! tube along straights and bends, held against the dies and the clamp of the
//! shop, and written as the table a bending machine works from.

mod check;
mod read;
mod table;

pub use check::{check, walls, Bent, Tubed};
pub use read::{read, NoTube};
pub use table::{Row, Table};

use glam::DVec3;

/// A piece of the middle line, run through from `from` to `to`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Piece {
    Straight {
        from: DVec3,
        to: DVec3,
    },
    Bend {
        center: DVec3,
        /// The direction it turns about, by the right hand.
        axis: DVec3,
        from: DVec3,
        /// Radians, positive.
        angle: f64,
    },
}

/// `v` turned about the unit `axis`.
pub(crate) fn turned(v: DVec3, axis: DVec3, angle: f64) -> DVec3 {
    glam::DQuat::from_axis_angle(axis, angle) * v
}

impl Piece {
    pub fn from(&self) -> DVec3 {
        match self {
            Piece::Straight { from, .. } | Piece::Bend { from, .. } => *from,
        }
    }

    pub fn to(&self) -> DVec3 {
        match self {
            Piece::Straight { to, .. } => *to,
            Piece::Bend {
                center,
                axis,
                from,
                angle,
            } => *center + turned(*from - *center, *axis, *angle),
        }
    }

    /// The direction it leaves with, and the one it arrives with.
    pub fn ways(&self) -> [DVec3; 2] {
        match self {
            Piece::Straight { from, to } => [(*to - *from).normalize_or_zero(); 2],
            Piece::Bend { center, axis, .. } => {
                [self.from(), self.to()].map(|p| axis.cross(p - *center).normalize_or_zero())
            }
        }
    }

    pub fn back(&self) -> Piece {
        match self {
            Piece::Straight { from, to } => Piece::Straight {
                from: *to,
                to: *from,
            },
            Piece::Bend {
                center,
                axis,
                angle,
                ..
            } => Piece::Bend {
                center: *center,
                axis: -*axis,
                from: self.to(),
                angle: *angle,
            },
        }
    }
}

/// A tube of one round section along straights and bends.
#[derive(Clone, Debug, PartialEq)]
pub struct Tube {
    /// Outside, mm.
    pub diameter: f64,
    /// `None`: a solid bar.
    pub wall: Option<f64>,
    pub(crate) pieces: Vec<Piece>,
    /// Faces that belong to neither the tube nor its ends: holes, notches,
    /// welded parts.
    pub others: usize,
}

impl Tube {
    /// Of the middle line, mm: what is cut off the tube before it is bent.
    pub fn length(&self) -> f64 {
        let one = |p: &Piece| match p {
            Piece::Straight { from, to } => from.distance(*to),
            Piece::Bend {
                center,
                from,
                angle,
                ..
            } => center.distance(*from) * angle,
        };
        self.pieces.iter().map(one).sum()
    }

    /// Of the material across the tube, mm².
    pub fn section(&self) -> f64 {
        let inner = self.wall.map_or(0.0, |w| self.diameter - 2.0 * w);
        0.25 * std::f64::consts::PI * (self.diameter * self.diameter - inner * inner)
    }

    /// The same tube, begun at its other end.
    pub fn back(&self) -> Tube {
        Tube {
            pieces: self.pieces.iter().rev().map(Piece::back).collect(),
            ..self.clone()
        }
    }

    /// Where it begins, and the direction into it.
    pub fn start(&self) -> (DVec3, DVec3) {
        let first = self.pieces.first();
        first.map_or((DVec3::ZERO, DVec3::X), |p| (p.from(), p.ways()[0]))
    }

    pub fn table(&self) -> Table {
        Table::of(&self.pieces)
    }
}
