// SPDX-License-Identifier: AGPL-3.0-or-later
//! A gas that reacts on the wall of a round channel it runs through slowly
//! (docs/design/coated-channels.md): the wall takes `speed × concentration`, the gas has to get
//! there by spreading, and the stream is slow at the wall and fast in the middle. SI units.

use crate::BurnError;

/// J/(mol K)
const R: f64 = 8.314_46;
/// Rings from the middle to the wall.
const RINGS: usize = 200;
/// Of the way: the first step, how much each is longer than the one before, and the longest.
const FIRST: f64 = 1e-6;
const GROWS: f64 = 1.05;
const LONGEST: f64 = 1.0 / 200.0;
/// Of the film between gas and wall far from the inlet, over the bore and the spreading.
const FAR: f64 = 3.656_8;

/// A channel and what runs through it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Coated {
    /// m
    pub radius: f64,
    pub length: f64,
    /// The mean of the stream, m/s.
    pub speed: f64,
    /// How fast the gas spreads in the other gas, m²/s.
    pub spreads: f64,
    /// m/s: what the wall takes over the concentration at it. May be endless.
    pub wall: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Passed {
    /// m, and what is left there of the gas, 0 to 1.
    pub course: Vec<[f64; 2]>,
}

impl Passed {
    pub fn left(&self) -> f64 {
        self.course[self.course.len() - 1][1]
    }

    /// Where only `left` is left, m.
    pub fn reaches(&self, left: f64) -> Option<f64> {
        let step = self.course.windows(2).find(|w| w[1][1] <= left)?;
        let part = (step[0][1] - left) / (step[0][1] - step[1][1]);
        Some(step[0][0] + part * (step[1][0] - step[0][0]))
    }
}

/// How much of a coat works whose `speed`, m/s, holds for all of it at once: the gas has to
/// spread, m²/s, into its `thickness`, m.
pub fn coat_at_work(speed: f64, thickness: f64, spreads: f64) -> f64 {
    let f = (speed * thickness / spreads).sqrt();
    match f < 1e-4 {
        true => 1.0,
        false => f.tanh() / f,
    }
}

/// m/s for a gas of `molar` kg/mol of which this part of all that hits the wall stays there.
pub fn sticking(part: f64, t: f64, molar: f64) -> f64 {
    part * (R * t / (2.0 * std::f64::consts::PI * molar)).sqrt()
}

/// Lines `below x(i-1) + middle x(i) + above x(i+1) = right`.
fn solved(below: &[f64], middle: &[f64], right: &mut [f64], above: &[f64]) {
    let n = middle.len();
    let mut up = vec![0.0; n];
    let mut last = middle[0];
    right[0] /= last;
    for i in 1..n {
        up[i] = above[i - 1] / last;
        last = middle[i] - below[i] * up[i];
        right[i] = (right[i] - below[i] * right[i - 1]) / last;
    }
    for i in (0..n - 1).rev() {
        right[i] -= up[i + 1] * right[i + 1];
    }
}

impl Coated {
    pub fn check(&self) -> Result<(), BurnError> {
        let good = |v: f64| v > 0.0 && v.is_finite();
        for (is_good, what) in [
            (good(self.radius) && good(self.length), "the channel"),
            (good(self.speed), "the speed of the gas"),
            (good(self.spreads), "how fast the gas spreads"),
            (self.wall > 0.0, "the speed of the wall"),
        ] {
            if !is_good {
                return Err(BurnError::BadInput(what));
            }
        }
        Ok(())
    }

    /// The way over the one in which the gas spreads to the wall.
    fn way(&self) -> f64 {
        self.spreads * self.length / (self.radius * self.radius * 2.0 * self.speed)
    }

    /// `[gas, wall]`: what holds the gas back, s/m, far from the inlet.
    fn holds(&self) -> [f64; 2] {
        [2.0 * self.radius / (FAR * self.spreads), 1.0 / self.wall]
    }

    /// The part of it that lies in the gas, not at the wall.
    pub fn in_gas(&self) -> f64 {
        let [gas, wall] = self.holds();
        gas / (gas + wall)
    }

    /// What is left by one number for each slice, as it is worked out by hand. Near the inlet
    /// too little reacts by it.
    pub fn left_by_hand(&self) -> f64 {
        let [gas, wall] = self.holds();
        (-2.0 * self.length / ((gas + wall) * self.radius * self.speed)).exp()
    }

    /// Along the channel, ring by ring. Way and radius are counted over the channel's own.
    pub fn passes(&self) -> Result<Passed, BurnError> {
        self.check()?;
        let h = 1.0 / RINGS as f64;
        let at = |i: usize| i as f64 * h;
        // What runs through each ring: the stream is 1 - r².
        let through = |r: f64| 0.5 * r * r - 0.25 * r.powi(4);
        let flow: Vec<f64> = (0..RINGS)
            .map(|i| through(at(i + 1)) - through(at(i)))
            .collect();
        // From each ring to the next one, and from the last to the wall.
        let to_wall = 1.0 / (0.5 * h + self.spreads / (self.wall * self.radius));
        let next: Vec<f64> = (1..RINGS).map(|i| at(i) / h).chain([to_wall]).collect();
        let before = |i: usize| if i == 0 { 0.0 } else { next[i - 1] };
        let gives = |c: &[f64], i: usize| {
            let on = if i + 1 < RINGS { c[i + 1] } else { 0.0 };
            let back = if i == 0 { c[0] } else { c[i - 1] };
            next[i] * (c[i] - on) + before(i) * (c[i] - back)
        };
        let step = |by: f64, right: &mut Vec<f64>| {
            let middle: Vec<f64> = (0..RINGS)
                .map(|i| flow[i] + by * (next[i] + before(i)))
                .collect();
            let below: Vec<f64> = (0..RINGS).map(|i| -by * before(i)).collect();
            let above: Vec<f64> = next.iter().map(|g| -by * g).collect();
            solved(&below, &middle, right, &above);
        };
        let whole: f64 = flow.iter().sum();
        let mean = |c: &[f64]| c.iter().zip(&flow).map(|(c, w)| c * w).sum::<f64>() / whole;
        let end = self.way();
        let (mut c, mut z, mut long) = (vec![1.0; RINGS], 0.0, FIRST * end);
        let mut course = vec![[0.0, 1.0]];
        // The middle of a step by the trapezium, its end by the two before: both damp what is
        // sharp at the inlet.
        let g = 2.0 - std::f64::consts::SQRT_2;
        while z < end * (1.0 - 1e-12) {
            let d = long.min(end - z);
            let mut mid: Vec<f64> = (0..RINGS)
                .map(|i| flow[i] * c[i] - 0.5 * g * d * gives(&c, i))
                .collect();
            step(0.5 * g * d, &mut mid);
            let [a, b] = [1.0 / (g * (2.0 - g)), (1.0 - g).powi(2) / (g * (2.0 - g))];
            let mut last: Vec<f64> = (0..RINGS)
                .map(|i| flow[i] * (a * mid[i] - b * c[i]))
                .collect();
            step((1.0 - g) / (2.0 - g) * d, &mut last);
            c = last;
            z += d;
            long = (long * GROWS).min(LONGEST * end);
            course.push([self.length * z / end, mean(&c)]);
        }
        match course.iter().all(|p| p[1].is_finite()) {
            true => Ok(Passed { course }),
            false => Err(BurnError::NotSettled),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A channel in which the wall takes `da` and the way is `way`, both as bare numbers.
    fn channel(da: f64, way: f64) -> Coated {
        let own = Coated {
            radius: 5e-4,
            length: 0.1,
            speed: 1.0,
            spreads: 2e-5,
            wall: 1.0,
        };
        Coated {
            wall: da * own.spreads / own.radius,
            length: way * own.radius.powi(2) * 2.0 * own.speed / own.spreads,
            ..own
        }
    }

    fn close(got: f64, want: f64, part: f64, what: &str) {
        assert!(
            (got / want - 1.0).abs() < part,
            "{what}: {got} is not {want}"
        );
    }

    /// Sums of the first shapes of the gas over the bore, worked out apart from this code.
    #[test]
    fn what_is_left_is_known() {
        for (da, way, left, by_hand) in [
            (1.0, 0.05, 0.860_585, 0.878_720),
            (1.0, 0.2, 0.572_183, 0.596_215),
            (1.0, 0.5, 0.255_004, 0.274_477),
            (10.0, 0.05, 0.644_372, 0.734_068),
            (10.0, 0.2, 0.244_912, 0.290_365),
            (10.0, 0.5, 0.036_620, 0.045_432),
        ] {
            let c = channel(da, way);
            close(c.passes().unwrap().left(), left, 5e-4, "what is left");
            close(c.left_by_hand(), by_hand, 1e-4, "by hand");
        }
    }

    /// Far from the inlet each way of the same length leaves the same part: 7.3136 for a wall
    /// that takes everything, 2.693701 and 6.334043 for others.
    #[test]
    fn far_on_it_falls_evenly() {
        for (da, falls) in [(1.0, 2.693_701), (10.0, 6.334_043), (1e9, 7.313_587)] {
            let left = |way: f64| channel(da, way).passes().unwrap().left().ln();
            close(left(0.5) - left(0.8), 0.3 * falls, 5e-4, "how it falls");
        }
    }

    #[test]
    fn a_thick_coat_works_in_part() {
        for (f, part) in [
            (0.1f64, 0.996_679_946),
            (1.0, 0.761_594_156),
            (3.0, 0.331_684_918),
        ] {
            close(coat_at_work(f * f, 1.0, 1.0), part, 1e-8, "the coat");
        }
        assert_eq!(coat_at_work(1e-12, 1.0, 1.0), 1.0);
        // Carbon monoxide at 600 K, 0.84 of what hits.
        close(sticking(0.84, 600.0, 0.02801), 141.424_76, 1e-6, "sticking");
    }

    #[test]
    fn it_reaches_what_is_asked() {
        let passed = channel(10.0, 0.5).passes().unwrap();
        let tenth = passed.reaches(0.1).unwrap();
        let ends = channel(10.0, 0.5).length;
        assert!(tenth > 0.4 * ends && tenth < ends);
        assert!(passed.reaches(0.01).is_none());
        let mut bad = channel(1.0, 1.0);
        bad.wall = 0.0;
        assert!(bad.passes().is_err());
    }
}
