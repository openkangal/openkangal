// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a part that amplifies does with its ends: is it steady, and which ends
//! give the most gain (D. M. Pozar, Microwave Engineering, 4th ed., chapter 12;
//! M. L. Edwards, J. H. Sinsky, IEEE Trans. MTT 40 (1992) 2303 for `mu`).

use crate::vector::ONE;
use crate::Matrix;
use faer::c64;

/// In the plane of what an end throws back.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Circle {
    pub middle: c64,
    pub radius: f64,
}

/// The ends that give the most gain, as what they throw back.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Match {
    pub source: c64,
    pub load: c64,
    /// Power out over power that is there to be had.
    pub gain: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transistor {
    s: [c64; 4],
    det: c64,
}

impl Transistor {
    /// `None` when it has not two ports or nothing comes through.
    pub fn of(s: &Matrix) -> Option<Transistor> {
        if s.size != 2 || !(s.at(1, 0).norm() > 0.0) {
            return None;
        }
        let all = [s.at(0, 0), s.at(0, 1), s.at(1, 0), s.at(1, 1)];
        let det = all[0] * all[3] - all[1] * all[2];
        Some(Transistor { s: all, det })
    }

    fn loop_gain(&self) -> f64 {
        (self.s[1] * self.s[2]).norm()
    }

    /// Above 1 it is steady whatever passive ends it has.
    pub fn mu(&self) -> f64 {
        let [s11, _, _, s22] = self.s;
        let below = (s22 - self.det * s11.conj()).norm() + self.loop_gain();
        (1.0 - s11.norm_sqr()) / below
    }

    /// Rollett's number; without a way back it has no end.
    pub fn k(&self) -> f64 {
        let [s11, _, _, s22] = self.s;
        let above = 1.0 - s11.norm_sqr() - s22.norm_sqr() + self.det.norm_sqr();
        above / (2.0 * self.loop_gain())
    }

    /// The loads for which the first port throws back as much as comes.
    pub fn at_load(&self) -> Option<Circle> {
        let [s11, _, _, s22] = self.s;
        self.circle(s11, s22)
    }

    /// The same of the sources and the second port.
    pub fn at_source(&self) -> Option<Circle> {
        let [s11, _, _, s22] = self.s;
        self.circle(s22, s11)
    }

    fn circle(&self, other: c64, own: c64) -> Option<Circle> {
        let below = own.norm_sqr() - self.det.norm_sqr();
        (below.abs() > 1e-12).then(|| Circle {
            middle: (own - self.det * other.conj()).conj() / below,
            radius: self.loop_gain() / below.abs(),
        })
    }

    /// `None` when it is not steady with all ends: there the gain has no end.
    pub fn best(&self) -> Option<Match> {
        if !(self.mu() > 1.0) {
            return None;
        }
        let [s11, _, s21, s22] = self.s;
        let end = |own: c64, other: c64| {
            let b = 1.0 + own.norm_sqr() - other.norm_sqr() - self.det.norm_sqr();
            let c = own - self.det * other.conj();
            if c.norm() < 1e-14 {
                return c64::new(0.0, 0.0);
            }
            let root = (b * b - 4.0 * c.norm_sqr()).max(0.0).sqrt();
            // The smaller of both, written so that nothing cancels.
            c.conj() * 2.0 / (b + b.signum() * root)
        };
        let (source, load) = (end(s11, s22), end(s22, s11));
        // With these ends, by its definition: also without a way back.
        let above = (1.0 - source.norm_sqr()) * s21.norm_sqr() * (1.0 - load.norm_sqr());
        let through = self.s[1] * s21 * source * load;
        let below = (ONE - s11 * source) * (ONE - s22 * load) - through;
        Some(Match {
            source,
            load,
            gain: above / below.norm_sqr(),
        })
    }
}
