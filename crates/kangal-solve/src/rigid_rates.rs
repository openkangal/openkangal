// SPDX-License-Identifier: AGPL-3.0-or-later
//! How fast the bodies move while linked coordinates are driven
//! (docs/design/kinematics.md "Graph"). The equations between the bodies
//! hold all the time, so their derivative is nought: J v = b, with the speed
//! of each driven value in b (Haug, Computer Aided Kinematics and Dynamics
//! of Mechanical Systems, 1989, chapter 3).

use crate::linalg::Qrcp;
use crate::rigid::{add, scale, Pose, Rigid, RigidOptions, V3};

/// The velocity of a body's origin and its angular velocity, in space.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rate {
    pub origin: V3,
    pub turn: V3,
}

impl Rate {
    /// The velocity of the point of the body that lies `arm` from its
    /// origin, in space.
    pub fn at(&self, arm: V3) -> V3 {
        add(self.origin, crate::rigid::cross(self.turn, arm))
    }
}

/// Below this share of the largest pivot the equations do not tell a motion:
/// a place where the linkage could go two ways, or a freedom nothing drives.
const SINGULAR: f64 = 1e-6;

impl Rigid {
    /// The rate of each body while the value of each relation `driven` (an
    /// index into `relations`, a linked one) changes by so much a second and
    /// the others stay. `None` where the equations do not tell: dead
    /// centres, a freedom left, commands against each other.
    pub fn rates(&self, driven: &[(usize, f64)], options: &RigidOptions) -> Option<Vec<Rate>> {
        let length = options.length.max(1e-9);
        let (cols, n) = self.columns();
        let mut out = vec![Rate::default(); self.bodies.len()];
        if n == 0 {
            return Some(out);
        }
        let bases = self.bases(&self.poses());
        let (_, owner, jt) = self.linearise(&bases, length);
        let qr = Qrcp::with_tolerance(n, &jt, SINGULAR);
        if qr.rank < n {
            return None;
        }
        let b: Vec<f64> = (owner.iter())
            .map(|k| driven.iter().find(|(i, _)| i == k).map_or(0.0, |d| d.1))
            .collect();
        let v = qr.min_norm_solve(&b);
        // An equation left out as doubled must hold too.
        let most = |x: &[f64]| x.iter().fold(0.0_f64, |m, v| m.max(v.abs()));
        let allowed = 1e-6 * (most(&v) + most(&b));
        let holds = jt.iter().zip(&b).all(|(row, b)| {
            let is: f64 = row.iter().zip(&v).map(|(j, v)| j * v).sum();
            (is - b).abs() <= allowed
        });
        if !holds {
            return None;
        }
        for (rate, c) in out.iter_mut().zip(cols) {
            let Some(c) = c else { continue };
            rate.origin = [v[c], v[c + 1], v[c + 2]];
            rate.turn = [v[c + 3], v[c + 4], v[c + 5]].map(|w| w / length);
        }
        Some(out)
    }

    /// The bodies `t` seconds on, each going on at its rate.
    pub fn moved_on(&self, rates: &[Rate], t: f64) -> Rigid {
        let mut out = self.clone();
        for (b, r) in out.bodies.iter_mut().zip(rates) {
            if b.fixed {
                continue;
            }
            let turn = crate::rigid::rotation(scale(r.turn, t));
            b.pose = Pose {
                rot: crate::rigid::matmul(&turn, &b.pose.rot),
                t: add(b.pose.t, scale(r.origin, t)),
            };
        }
        out
    }
}

#[cfg(test)]
#[path = "rigid_rates_tests.rs"]
mod tests;
