// SPDX-License-Identifier: AGPL-3.0-or-later
//! A heavy line from a thing that floats to an anchor, its lower part on the ground. It does
//! not stretch.

/// N, m.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    pub length: f64,
    /// In water, N/m.
    pub weight: f64,
    /// Of its upper end over the ground.
    pub height: f64,
}

/// How it hangs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hangs {
    /// The part off the ground, m.
    pub hanging: f64,
    /// From the anchor to the upper end, level, m.
    pub away: f64,
    /// At the upper end, N.
    pub pull: f64,
    /// N for a metre further away.
    pub stiff: f64,
}

impl Line {
    /// With the level pull `pull`, N; `None`: it would lift the anchor.
    pub fn hangs(&self, pull: f64) -> Option<Hangs> {
        let (a, b) = (pull / self.weight, self.height);
        let hanging = (b * b + 2.0 * b * a).sqrt();
        if !(pull > 0.0 && hanging <= self.length) {
            return None;
        }
        let bow = (1.0 + b / a).acosh();
        Some(Hangs {
            hanging,
            away: self.length - hanging + a * bow,
            pull: pull + self.weight * b,
            stiff: self.weight / (bow - 2.0 / (1.0 + 2.0 * a / b).sqrt()),
        })
    }

    /// The most level pull before the anchor is lifted, N.
    pub fn most(&self) -> f64 {
        let (l, b) = (self.length, self.height);
        self.weight * (l * l - b * b) / (2.0 * b)
    }

    /// The level pull that keeps the upper end `away` m from the anchor. `None`: slack, or the
    /// anchor would be lifted.
    pub fn pulled(&self, away: f64) -> Option<f64> {
        let (mut low, mut high) = (0.0, self.most());
        if !(high > 0.0 && away > self.length - self.height) {
            return None;
        }
        if self.hangs(high * (1.0 - 1e-12))?.away < away {
            return None;
        }
        for _ in 0..200 {
            let middle = 0.5 * (low + high);
            match self.hangs(middle) {
                Some(h) if h.away < away => low = middle,
                _ => high = middle,
            }
        }
        Some(0.5 * (low + high))
    }
}
