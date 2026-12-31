// SPDX-License-Identifier: AGPL-3.0-or-later
//! The matrices of a rotor. Unknowns: the displacement and the slope along
//! the axis at every station in the plane of `x`, then those in the plane of
//! `y`. With `u` the two planes:
//!
//! `M u'' + C u' + K u = F`; behind both planes stand the unknowns of the
//! housing, if there is one; the turning adds `w G` to `C` from `y'` to `x`
//! and `-w G` from `x'` to `y`.

use crate::beam::Beam;
use crate::{Rotor, RotorError};
use faer::Mat;

/// Everything at one speed.
pub(crate) struct Matrices {
    /// The unknowns of the shaft in one plane.
    pub plane: usize,
    pub mass: Mat<f64>,
    pub damping: Mat<f64>,
    pub stiffness: Mat<f64>,
}

impl Rotor {
    /// Unknowns in one plane.
    pub(crate) fn plane(&self) -> usize {
        2 * self.stations.len()
    }

    pub(crate) fn matrices(&self, speed: f64) -> Result<Matrices, RotorError> {
        self.check()?;
        if !speed.is_finite() {
            return Err(RotorError::BadValue("the speed"));
        }
        let n = self.plane();
        let under = self.housing.as_ref().map_or(0, |h| h.size());
        let zero = || Mat::<f64>::zeros(2 * n + under, 2 * n + under);
        let mut out = Matrices {
            plane: n,
            mass: zero(),
            damping: zero(),
            stiffness: zero(),
        };
        for piece in &self.shaft {
            let length = self.stations[piece.gap + 1] - self.stations[piece.gap];
            let beam = Beam::new(piece, length, self.without_shear);
            for i in 0..4 {
                for j in 0..4 {
                    let (r, c) = (2 * piece.gap + i, 2 * piece.gap + j);
                    let k = beam.stiffness[i][j];
                    out.both(r, c, [beam.mass[i][j], piece.loss_time * k, k]);
                    out.gyroscopic(r, c, speed * beam.gyroscopic[i][j]);
                    // The damping of the material sees the whirling from the
                    // turning shaft: -b K (u' - i w u).
                    let driven = speed * piece.loss_time * k;
                    out.stiffness[(r, n + c)] += driven;
                    out.stiffness[(n + r, c)] -= driven;
                }
            }
        }
        for d in &self.discs {
            let at = 2 * d.station;
            out.both(at, at, [d.mass, 0.0, 0.0]);
            out.both(at + 1, at + 1, [d.diametral, 0.0, 0.0]);
            out.gyroscopic(at + 1, at + 1, speed * d.polar);
        }
        for (k, b) in self.bearings.iter().enumerate() {
            let own = b.at(speed);
            let seen = self.seen(k);
            for i in 0..2 {
                for j in 0..2 {
                    out.through(&seen[i], &seen[j], [own.damping[i][j], own.stiffness[i][j]]);
                }
                out.through(&seen[2 + i], &seen[2 + i], [0.0, own.tilting]);
            }
        }
        if let Some(h) = &self.housing {
            for (k, mass) in h.mass.iter().enumerate() {
                let at = (2 * n + k / under, 2 * n + k % under);
                out.mass[at] += mass;
                out.damping[at] += h.damping[k];
                out.stiffness[at] += h.stiffness[k];
            }
        }
        Ok(out)
    }
}

impl Matrices {
    /// Adds to mass, damping and stiffness of both planes.
    fn both(&mut self, r: usize, c: usize, [mass, damping, stiffness]: [f64; 3]) {
        let n = self.plane;
        for first in [0, n] {
            self.mass[(first + r, first + c)] += mass;
            self.damping[(first + r, first + c)] += damping;
            self.stiffness[(first + r, first + c)] += stiffness;
        }
    }

    fn gyroscopic(&mut self, r: usize, c: usize, v: f64) {
        let n = self.plane;
        self.damping[(r, n + c)] += v;
        self.damping[(n + r, c)] -= v;
    }

    /// Adds damping and stiffness that push along `pushed` by what is seen
    /// along `seen`.
    fn through(&mut self, pushed: &[(usize, f64)], seen: &[(usize, f64)], by: [f64; 2]) {
        for (r, a) in pushed {
            for (c, b) in seen {
                self.damping[(*r, *c)] += by[0] * a * b;
                self.stiffness[(*r, *c)] += by[1] * a * b;
            }
        }
    }
}
