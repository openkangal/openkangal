// SPDX-License-Identifier: AGPL-3.0-or-later
//! Eddies by their size (Prandtl 1925): near a wall 0.41 of the way to it, never larger than
//! the largest of the passage. One formula without equations of its own: right enough for
//! where a jet comes off an edge, not for its friction far behind.

use super::super::momentum::Rubs;
use super::super::rims::Rim;
use super::super::state::{Room, State};
use crate::parallel;
use crate::turbulence::{away, friction_velocity};
use glam::DMat3;

const KAPPA: f64 = 0.41;

pub(super) struct Eddies {
    /// By cell, m.
    size: Vec<f64>,
}

impl Eddies {
    pub fn new(room: &Room, most: f64) -> Eddies {
        let walls: Vec<bool> = room.rims.iter().map(|r| *r == Rim::Sticks).collect();
        let far = away(&room.cells, &walls);
        Eddies {
            size: (far.into_iter())
                .map(|(d, _)| (KAPPA * d).min(most))
                .collect(),
        }
    }

    /// The thickness of the mixture with its eddies.
    pub fn rubs(&self, room: &Room, s: &State, share: &[f64], slopes: &[DMat3]) -> Rubs {
        let even = Rubs::even(room, share);
        let inside = parallel::collect(share.len(), 30, |c| {
            let m = slopes[c];
            let both = (m + m.transpose()) * 0.5;
            let square = |v: glam::DVec3| v.length_squared();
            let sum = square(both.x_axis) + square(both.y_axis) + square(both.z_axis);
            even.inside[c] + s.density[c] * self.size[c].powi(2) * (2.0 * sum).sqrt()
        });
        let at_walls = parallel::collect(room.rims.len(), 100, |k| {
            let c = room.cells.bounds[k].cell as usize;
            if room.rims[k] != Rim::Sticks {
                return 0.0;
            }
            let shape = &room.cells.bound[k];
            let v = s.velocity[c];
            let speed = (v - shape.unit * v.dot(shape.unit)).length();
            if speed <= 0.0 {
                return even.inside[c];
            }
            let nu = even.inside[c] / s.density[c];
            let star = friction_velocity(speed, shape.apart, nu, 0.0, 0.0);
            s.density[c] * star * star * shape.apart / speed
        });
        Rubs { inside, at_walls }
    }
}
