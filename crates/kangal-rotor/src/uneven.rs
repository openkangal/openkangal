// SPDX-License-Identifier: AGPL-3.0-or-later
//! A shaft that is not round: a flat, a keyway, two poles. It bends more
//! easily one way than the other, and both ways turn with it
//! (docs/design/uneven-shaft.md).
//!
//! Seen from the shaft everything stands still as long as the bearings are the
//! same all round. With `w` the speed, `J = [0 -1; 1 0]`, `L` the mass of the
//! ways, `T` that of the tilting of the sections:
//!
//! `M x'' + (C + 2 w L J) x' + (K - w² (L - T) + w C J) x = f`
//!
//! A mass off the axis stands still as a load, the weight goes round backward
//! once a turn, and seen from outside its answer swings twice a turn.

use crate::beam::Beam;
use crate::matrices::Matrices;
use crate::unbalance::swing;
use crate::whirl::AtRest;
use crate::{Rotor, RotorError};
use faer::{Mat, Side};
use kangal_response::Complex;

/// How far a piece of a shaft is from round.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct OutOfRound {
    /// The largest second moment of its section is `1 + part` times the mean,
    /// the smallest `1 - part`.
    pub part: f64,
    /// Where the way it bends the hardest stands around the shaft, radians.
    pub angle: f64,
}

/// A rotor whose shaft is not round, on bearings that are the same all round.
#[derive(Clone, Debug, PartialEq)]
pub struct UnevenRotor {
    /// With the mean second moment of each piece.
    pub rotor: Rotor,
    /// One for each piece of its shaft.
    pub shaft: Vec<OutOfRound>,
}

/// Speeds between which the shaft swings up by itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Band {
    pub from: f64,
    /// The highest speed looked at when it goes on beyond.
    pub to: f64,
    /// The fastest growth inside, 1/s, and the speed it is at.
    pub growth: f64,
    pub at: f64,
}

/// What a steady force does to the turning shaft, seen from outside.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sagging {
    pub speed: f64,
    /// The largest way that stands still, over all stations.
    pub sag: f64,
    /// The largest radius of the circle run through twice a turn.
    pub twice: f64,
}

/// Growth below this part of the lowest own speed is rounding.
const GROWS: f64 = 1e-4;
/// Rounds that close in on the end of a band.
const ROUNDS: usize = 40;
/// Speeds looked at inside a band for its fastest growth.
const INSIDE: usize = 24;
/// Two critical speeds nearer than this part of the highest speed are one: a
/// band so narrow is passed at once.
const APART: f64 = 1e-6;
/// Values of a bearing in two directions differ by less when it is even.
const EVEN: f64 = 1e-9;

/// The equations in the axes of the shaft.
struct Turned {
    all: Matrices,
    /// Those of the shaft at rest on the bearings as they are at the speed.
    still: Matrices,
    /// The mass of the ways, in one plane.
    ways: Mat<f64>,
}

impl UnevenRotor {
    fn check(&self) -> Result<(), RotorError> {
        self.rotor.check()?;
        let sound = |o: &OutOfRound| (0.0..1.0).contains(&o.part) && o.angle.is_finite();
        if self.shaft.len() != self.rotor.shaft.len() || !self.shaft.iter().all(sound) {
            return Err(RotorError::BadValue("how far the shaft is from round"));
        }
        let even = |m: &[[f64; 2]; 2]| {
            let size = m.iter().flatten().fold(0.0f64, |s, v| s.max(v.abs()));
            let off = (m[0][0] - m[1][1]).abs().max((m[0][1] + m[1][0]).abs());
            off <= EVEN * size
        };
        if self.rotor.housing.is_some() {
            return Err(RotorError::BadValue(
                "a housing that moves, under a shaft that is not round,",
            ));
        }
        let points = self.rotor.bearings.iter().flat_map(|b| &b.points);
        for p in points {
            if !(even(&p.stiffness) && even(&p.damping)) {
                return Err(RotorError::BadValue(
                    "a bearing that is stiffer one way than the other, under a shaft that is not \
                     round,",
                ));
            }
        }
        Ok(())
    }

    fn turned(&self, speed: f64) -> Result<Turned, RotorError> {
        self.check()?;
        if !speed.is_finite() {
            return Err(RotorError::BadValue("the speed"));
        }
        let (r, n) = (&self.rotor, self.rotor.plane());
        let zero = || Mat::<f64>::zeros(2 * n, 2 * n);
        let (mut mass, mut damping, mut held) = (zero(), zero(), zero());
        // Beside the stiffness of shaft and bearings.
        let mut more = zero();
        let mut ways = Mat::<f64>::zeros(n, n);
        for (piece, off) in r.shaft.iter().zip(&self.shaft) {
            let length = r.stations[piece.gap + 1] - r.stations[piece.gap];
            let beam = Beam::new(piece, length, r.without_shear);
            let (s, c) = (2.0 * off.angle).sin_cos();
            // The part each block of two planes takes of what bends.
            let by = [[off.part * c, off.part * s], [off.part * s, -off.part * c]];
            for i in 0..4 {
                for j in 0..4 {
                    let (row, col) = (2 * piece.gap + i, 2 * piece.gap + j);
                    // The gyroscopic matrix has twice the inertia of tilting.
                    let tilting = 0.5 * beam.gyroscopic[i][j];
                    let way = beam.mass[i][j] - tilting;
                    ways[(row, col)] += way;
                    for (p, by) in by.iter().enumerate() {
                        for (q, by) in by.iter().enumerate() {
                            let at = (p * n + row, q * n + col);
                            let one = f64::from(u8::from(p == q));
                            let k = one * beam.stiffness[i][j] + by * beam.bending[i][j];
                            let t = (one + by) * tilting;
                            held[at] += k;
                            mass[at] += one * way + t;
                            // The loss of the material turns with the shaft.
                            damping[at] += piece.loss_time * k;
                            more[at] += speed * speed * (t - one * way);
                        }
                    }
                }
            }
        }
        for d in &r.discs {
            let at = 2 * d.station;
            ways[(at, at)] += d.mass;
            for first in [0, n] {
                let (way, tilt) = (first + at, first + at + 1);
                mass[(way, way)] += d.mass;
                mass[(tilt, tilt)] += d.diametral;
                more[(way, way)] -= speed * speed * d.mass;
                more[(tilt, tilt)] += speed * speed * (d.polar - d.diametral);
            }
            let turning = speed * (2.0 * d.diametral - d.polar);
            damping[(at + 1, n + at + 1)] -= turning;
            damping[(n + at + 1, at + 1)] += turning;
        }
        for i in 0..n {
            for j in 0..n {
                damping[(i, n + j)] -= 2.0 * speed * ways[(i, j)];
                damping[(n + i, j)] += 2.0 * speed * ways[(i, j)];
            }
        }
        for b in &r.bearings {
            let (at, own) = (2 * b.station, b.at(speed));
            for p in 0..2 {
                for q in 0..2 {
                    let to = (p * n + at, q * n + at);
                    held[to] += own.stiffness[p][q];
                    damping[to] += own.damping[p][q];
                }
                // At rest outside, so it goes round as seen from the shaft.
                more[(p * n + at, at)] += speed * own.damping[p][1];
                more[(p * n + at, n + at)] -= speed * own.damping[p][0];
                held[(p * n + at + 1, p * n + at + 1)] += own.tilting;
            }
        }
        Ok(Turned {
            all: Matrices {
                plane: n,
                mass: mass.clone(),
                damping,
                stiffness: &held + &more,
            },
            still: Matrices {
                plane: n,
                mass,
                damping: zero(),
                stiffness: held,
            },
            ways,
        })
    }

    /// The fastest growth of a motion at `speed` in 1/s (below zero: all die
    /// out), and the lowest own speed of the shaft at rest.
    fn fastest(&self, speed: f64) -> Result<[f64; 2], RotorError> {
        let m = self.turned(speed)?;
        let rest = AtRest::of(&m.still)?;
        let r = rest.omega.len();
        let reduced = |a: &Mat<f64>| rest.p.transpose() * a * &rest.p;
        let (damping, stiffness) = (reduced(&m.all.damping), reduced(&m.all.stiffness));
        let w = &rest.omega;
        // In `y = (W q, q')`, as in `whirl.rs`.
        let a = Mat::from_fn(2 * r, 2 * r, |i, j| match (i < r, j < r) {
            (true, true) => 0.0,
            (true, false) => f64::from(u8::from(i == j - r)) * w[i],
            (false, true) => -stiffness[(i - r, j)] / w[j],
            (false, false) => -damping[(i - r, j - r)],
        });
        let eigen = a.eigen().map_err(|_| RotorError::NoConvergence)?;
        let growth = (0..2 * r).map(|k| eigen.S()[k].re);
        Ok([growth.fold(f64::NEG_INFINITY, f64::max), w[0]])
    }

    /// The fastest growth of a motion at `speed`, 1/s; 0 when none grows.
    pub fn growth(&self, speed: f64) -> Result<f64, RotorError> {
        let [growth, lowest] = self.fastest(speed)?;
        Ok(match growth > GROWS * lowest {
            true => growth,
            false => 0.0,
        })
    }

    /// In how many ways the pull of the turning is stronger than the
    /// stiffness at `speed`. It goes up by one at every critical speed, and
    /// with an odd number the shaft gives way.
    fn overcome(&self, speed: f64) -> Result<usize, RotorError> {
        let m = self.turned(speed)?;
        let k = &m.all.stiffness;
        let n = k.nrows();
        // Scaled to a diagonal of about one: slopes and ways are unlike.
        let by: Vec<f64> = (0..n)
            .map(|i| m.still.stiffness[(i, i)].sqrt().recip())
            .collect();
        let even = Mat::from_fn(n, n, |i, j| 0.5 * by[i] * (k[(i, j)] + k[(j, i)]) * by[j]);
        let eigen = even.self_adjoint_eigen(Side::Lower);
        let eigen = eigen.map_err(|_| RotorError::NoConvergence)?;
        Ok((0..n).filter(|&i| eigen.S()[i] < 0.0).count())
    }

    /// The speeds up to `most` at which it swings up by itself. `steps`: how
    /// many speeds are looked at evenly; the narrow bands between two critical
    /// speeds are found besides.
    pub fn bands(
        &self,
        most: f64,
        steps: usize,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Vec<Band>, RotorError> {
        if !(most > 0.0 && most.is_finite()) || steps == 0 {
            return Err(RotorError::BadValue("the highest speed"));
        }
        let ask = || match stopped() {
            true => Err(RotorError::Stopped),
            false => Ok(()),
        };
        let mut speeds: Vec<f64> = (0..=steps)
            .map(|i| most * i as f64 / steps as f64)
            .collect();
        let mut over = Vec::with_capacity(speeds.len());
        for &s in &speeds {
            ask()?;
            over.push(self.overcome(s)?);
        }
        let mut open: Vec<[(f64, usize); 2]> = (0..steps)
            .map(|i| [(speeds[i], over[i]), (speeds[i + 1], over[i + 1])])
            .collect();
        while let Some([low, high]) = open.pop() {
            // Two ways more: a whole band is between them. One: an end of it.
            let near = match high.1.abs_diff(low.1) {
                0 => continue,
                1 => 0.1 / steps as f64,
                _ => APART,
            };
            if high.0 - low.0 < near * most {
                continue;
            }
            ask()?;
            let middle = 0.5 * (low.0 + high.0);
            let own = (middle, self.overcome(middle)?);
            speeds.push(middle);
            open.extend([[low, own], [own, high]]);
        }
        speeds.sort_by(f64::total_cmp);
        let mut seen = Vec::with_capacity(speeds.len());
        for s in speeds {
            ask()?;
            seen.push((s, self.growth(s)?));
        }
        let mut out: Vec<Band> = Vec::new();
        let mut from = (seen[0].1 > 0.0).then_some(seen[0].0);
        for w in seen.windows(2) {
            let [(low, below), (high, above)] = [w[0], w[1]];
            match (below > 0.0, above > 0.0) {
                (false, true) => from = Some(self.edge(low, high)?),
                (true, false) => {
                    let to = self.edge(high, low)?;
                    out.extend(from.take().map(|from| Band {
                        from,
                        to,
                        growth: 0.0,
                        at: from,
                    }));
                }
                _ => {}
            }
        }
        out.extend(from.map(|from| Band {
            from,
            to: most,
            growth: 0.0,
            at: from,
        }));
        for b in &mut out {
            for i in 1..INSIDE {
                ask()?;
                let at = b.from + (b.to - b.from) * i as f64 / INSIDE as f64;
                let growth = self.growth(at)?;
                if growth > b.growth {
                    (b.growth, b.at) = (growth, at);
                }
            }
        }
        Ok(out)
    }

    /// Where the growing begins between a `calm` speed and one where it grows.
    fn edge(&self, mut calm: f64, mut grows: f64) -> Result<f64, RotorError> {
        for _ in 0..ROUNDS {
            let middle = 0.5 * (calm + grows);
            match self.growth(middle)? > 0.0 {
                true => grows = middle,
                false => calm = middle,
            }
        }
        Ok(0.5 * (calm + grows))
    }

    /// The shaft lying under a pull of `gravity` (a length over a time
    /// squared) across it, turning with `speed`.
    pub fn sagging(&self, speed: f64, gravity: f64) -> Result<Sagging, RotorError> {
        let m = self.turned(speed)?;
        let n = self.rotor.plane();
        let mut force = vec![Complex::ZERO; 2 * n];
        for i in 0..n {
            let pull: f64 = (0..n).step_by(2).map(|j| m.ways[(i, j)]).sum();
            // `(cos w t, -sin w t)`: it goes round backward.
            force[i] = Complex::new(gravity * pull, 0.0);
            force[n + i] = Complex::new(0.0, gravity * pull);
        }
        let (x, _) = swing(&m.all, speed, &force)?;
        let (mut sag, mut twice) = (0.0f64, 0.0f64);
        for at in (0..n).step_by(2) {
            let turned = Complex::I * x[n + at];
            twice = twice.max(0.5 * (x[at] + turned).amplitude());
            sag = sag.max(0.5 * (x[at] + turned * -1.0).amplitude());
        }
        Ok(Sagging { speed, sag, twice })
    }
}

#[cfg(test)]
#[path = "uneven_tests.rs"]
mod tests;
