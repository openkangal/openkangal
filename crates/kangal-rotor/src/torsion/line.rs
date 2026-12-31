// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a shaft line is made of, and its matrices.

use crate::{Rotor, RotorError};
use faer::Mat;

/// A disc that turns `ratio` times as fast as the shaft of ratio 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LineDisc {
    /// About its own axis.
    pub inertia: f64,
    pub ratio: f64,
}

/// What twists between two discs of one speed: a piece of shaft, a coupling.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LineLink {
    pub ends: [usize; 2],
    /// Torque for an angle of 1 rad between its ends.
    pub stiffness: f64,
    /// Torque when that angle grows by 1 rad in a second.
    pub damping: f64,
    /// Its own, spread evenly along it.
    pub inertia: f64,
    pub ratio: f64,
}

/// Discs and what is between them, all of one piece.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShaftLine {
    pub discs: Vec<LineDisc>,
    pub links: Vec<LineLink>,
}

/// One more disc of a branch, and what leads to it from the one before.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Coupled {
    pub inertia: f64,
    /// Of what is before it, felt at its own speed. 0: it is fixed to the one
    /// before, or meshes with it when its speed is another.
    pub stiffness: f64,
    pub damping: f64,
    /// How often it turns while the shaft of ratio 1 turns once.
    pub ratio: f64,
}

impl ShaftLine {
    /// The shaft and the discs of `rotor`; a disc stands at each station.
    pub fn of(rotor: &Rotor) -> Result<ShaftLine, RotorError> {
        rotor.check()?;
        let still = LineDisc {
            inertia: 0.0,
            ratio: 1.0,
        };
        let mut discs = vec![still; rotor.stations.len()];
        for d in &rotor.discs {
            discs[d.station].inertia += d.polar;
        }
        let link = |p: &crate::ShaftPiece| {
            let length = rotor.stations[p.gap + 1] - rotor.stations[p.gap];
            // Of a round section, about the axis.
            let polar = 2.0 * p.second_moment();
            let stiffness = p.young / (2.0 * (1.0 + p.poisson)) * polar / length;
            LineLink {
                ends: [p.gap, p.gap + 1],
                stiffness,
                damping: p.loss_time * stiffness,
                inertia: p.density * polar * length,
                ratio: 1.0,
            }
        };
        let links = rotor.shaft.iter().map(link).collect();
        Ok(ShaftLine { discs, links })
    }

    /// Couples a branch to disc `at`, one after the other. The disc each of
    /// `chain` became, and the link that leads to it; none for one that is
    /// fixed to the one before.
    pub fn couple(
        &mut self,
        at: usize,
        chain: &[Coupled],
    ) -> Result<Vec<(usize, Option<usize>)>, RotorError> {
        if at >= self.discs.len() {
            return Err(RotorError::NoSuchStation(at));
        }
        let mut before = at;
        let mut out = Vec::with_capacity(chain.len());
        for c in chain {
            let values = [c.inertia, c.stiffness, c.damping];
            if !values.iter().all(|v| *v >= 0.0 && v.is_finite()) {
                return Err(RotorError::BadValue("a coupled disc"));
            }
            if !(c.ratio > 0.0 && c.ratio.is_finite()) {
                return Err(RotorError::BadValue("the ratio of a gear"));
            }
            if c.stiffness == 0.0 {
                // It turns with the one before, whatever the speeds of both.
                let own = &mut self.discs[before];
                own.inertia += c.inertia * (c.ratio / own.ratio).powi(2);
                out.push((before, None));
                continue;
            }
            self.discs.push(LineDisc {
                inertia: c.inertia,
                ratio: c.ratio,
            });
            let own = self.discs.len() - 1;
            self.links.push(LineLink {
                ends: [before, own],
                stiffness: c.stiffness,
                damping: c.damping,
                inertia: 0.0,
                ratio: c.ratio,
            });
            out.push((own, Some(self.links.len() - 1)));
            before = own;
        }
        Ok(out)
    }

    /// Has anything in it a damping?
    pub fn is_damped(&self) -> bool {
        self.links.iter().any(|l| l.damping > 0.0)
    }

    pub(super) fn check(&self) -> Result<(), RotorError> {
        let count = self.discs.len();
        if count < 2 {
            return Err(RotorError::BadValue("a line of less than two discs"));
        }
        let sound = |v: f64| v >= 0.0 && v.is_finite();
        let turns = |v: f64| v > 0.0 && v.is_finite();
        if !(self.discs.iter()).all(|d| sound(d.inertia) && turns(d.ratio)) {
            return Err(RotorError::BadValue("a disc of the line"));
        }
        for l in &self.links {
            if let Some(end) = l.ends.into_iter().find(|e| *e >= count) {
                return Err(RotorError::NoSuchStation(end));
            }
            if !(turns(l.stiffness) && sound(l.damping) && sound(l.inertia) && turns(l.ratio)) {
                return Err(RotorError::BadValue("a piece between two discs"));
            }
        }
        // All of one piece, or parts of it turn without knowing of each other.
        let mut joined = vec![false; count];
        joined[0] = true;
        for _ in 0..count {
            for l in &self.links {
                let [a, b] = l.ends;
                let either = joined[a] || joined[b];
                (joined[a], joined[b]) = (either, either);
            }
        }
        match joined.iter().position(|j| !j) {
            Some(loose) => Err(RotorError::Gap(loose - 1)),
            None => Ok(()),
        }
    }

    /// Inertia, damping and stiffness as the shaft of ratio 1 feels them.
    pub(super) fn matrices(&self) -> Result<[Mat<f64>; 3], RotorError> {
        self.check()?;
        let n = self.discs.len();
        let mut out = [0; 3].map(|_| Mat::<f64>::zeros(n, n));
        for (i, d) in self.discs.iter().enumerate() {
            out[0][(i, i)] += d.inertia * d.ratio.powi(2);
        }
        for l in &self.links {
            let square = l.ratio.powi(2);
            for (r, i) in l.ends.into_iter().enumerate() {
                for (c, j) in l.ends.into_iter().enumerate() {
                    let same = r == c;
                    // Half way between all of it at the ends and the even
                    // shape: the errors of both cancel to the fourth order.
                    let part = if same { 5.0 } else { 1.0 } / 12.0;
                    out[0][(i, j)] += square * l.inertia * part;
                    let sign = if same { 1.0 } else { -1.0 };
                    out[1][(i, j)] += sign * square * l.damping;
                    out[2][(i, j)] += sign * square * l.stiffness;
                }
            }
        }
        if (0..n).any(|i| out[0][(i, i)] <= 0.0) {
            return Err(RotorError::BadValue("a disc without inertia"));
        }
        Ok(out)
    }
}
