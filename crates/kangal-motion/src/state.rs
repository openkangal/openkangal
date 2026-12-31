// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where the bodies are and how they move.

use glam::{DMat3, DQuat, DVec3};

/// Where a body is: its centre of mass, and its turn from the position the
/// model is told in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub at: DVec3,
    pub turn: DQuat,
}

impl Place {
    /// Point `p` of the body, seen from its centre as the model tells it.
    pub fn point(&self, p: DVec3) -> DVec3 {
        self.at + self.turn * p
    }

    /// Direction `d` of the body.
    pub fn direction(&self, d: DVec3) -> DVec3 {
        self.turn * d
    }

    /// Direction `d` of the space, seen from the body.
    pub fn back(&self, d: DVec3) -> DVec3 {
        self.turn.conjugate() * d
    }

    /// Moved on by `t` and turned by the rotation vector `r`.
    pub(crate) fn moved(&self, t: DVec3, r: DVec3) -> Place {
        Place {
            at: self.at + t,
            turn: (DQuat::from_scaled_axis(r) * self.turn).normalize(),
        }
    }
}

/// How a body moves: its centre of mass, and its turning, rad/s about axes of
/// the space.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Speed {
    pub along: DVec3,
    pub turning: DVec3,
}

impl Speed {
    /// Of a place `arm` away from the centre.
    pub(crate) fn at(&self, arm: DVec3) -> DVec3 {
        self.along + self.turning.cross(arm)
    }
}

/// Everything that decides how the motion goes on.
#[derive(Clone, Debug)]
pub(crate) struct State {
    pub places: Vec<Place>,
    pub speeds: Vec<Speed>,
    /// The angle of each joint that turns, where it was last looked at: an
    /// angle is read within half a turn of it.
    pub turned: Vec<f64>,
    /// How fast each stop, contact, pair of wheels, joint with play and cam
    /// was met; 0 while it is open.
    pub met: Vec<f64>,
    /// How much unstretched belt is in each span of the belts.
    pub ropes: Vec<f64>,
    /// How far each shape of the bodies that bend is out, and how fast it
    /// goes on: all shapes in one row.
    pub bent: Vec<f64>,
    pub bending: Vec<f64>,
    /// Nothing bends yet: so it is while the start is looked for.
    pub stiff: bool,
}

/// The inertia `own` of a body turned with it.
pub(crate) fn turned_inertia(own: &DMat3, place: &Place) -> DMat3 {
    let r = DMat3::from_quat(place.turn);
    r * *own * r.transpose()
}
