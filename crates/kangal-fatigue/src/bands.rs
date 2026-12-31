// SPDX-License-Identifier: AGPL-3.0-or-later
//! Damage of cycles that are spread differently at every node: a wide band
//! after T. Dirlik (1985), a sine in the middle of a random stress (S. O.
//! Rice, 1945), and a sine whose frequency runs through a range
//! (docs/design/fatigue.md, "Random vibration").

use crate::{compute, FatigueCase, FatigueError, Loading, Measure, Strength};
use std::f64::consts::TAU;

/// The damage of one cycle over its amplitude, read from a table: the same
/// curve, factors and sum as for any other loading.
pub(crate) struct PerCycle {
    /// The logarithm of the smallest amplitude, and the step of it.
    from: f64,
    step: f64,
    damage: Vec<f64>,
}

/// Points of the table, over so many powers of e.
const POINTS: usize = 1000;
const REACH: f64 = 7.0;

impl PerCycle {
    /// Up to `largest`, MPa.
    pub fn of(
        strength: &Strength,
        largest: f64,
        progress: &mut dyn FnMut(f64) -> bool,
    ) -> Result<PerCycle, FatigueError> {
        let largest = largest.max(f64::MIN_POSITIVE.sqrt());
        let (step, from) = (REACH / (POINTS - 1) as f64, largest.ln() - REACH);
        let field: Vec<[f64; 6]> = (0..POINTS)
            .map(|i| [(from + i as f64 * step).exp(), 0.0, 0.0, 0.0, 0.0, 0.0])
            .collect();
        let case = FatigueCase {
            measure: Measure::SignedVonMises,
            wanted: 1.0,
            ..FatigueCase::new(&field, Loading::Reversed, strength.clone())
        };
        let damage = compute(&case, progress)?.damage;
        Ok(PerCycle { from, step, damage })
    }

    /// Straight between the points in a diagram with logarithmic axes; what is
    /// a thousandth of the largest does nothing.
    pub fn at(&self, amplitude: f64) -> f64 {
        let place = (amplitude.max(f64::MIN_POSITIVE).ln() - self.from) / self.step;
        if place < 0.0 {
            return 0.0;
        }
        let i = (place as usize).min(self.damage.len() - 2);
        let (a, b, part) = (self.damage[i], self.damage[i + 1], place - i as f64);
        match a > 0.0 && b > 0.0 {
            true => a * ((b / a).ln() * part).exp(),
            false => a + (b - a) * part,
        }
    }

    /// The slope of the S-N curve that counts for `amplitude`; endless at an
    /// endurance limit.
    fn slope(&self, amplitude: f64) -> f64 {
        const LESS: f64 = 0.98;
        (self.at(amplitude) / self.at(LESS * amplitude)).ln() / -LESS.ln()
    }
}

/// The amplitudes of a random stress of any band, in root mean squares of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dirlik {
    d: [f64; 3],
    q: f64,
    r: f64,
}

/// More regular than this it is a narrow band, for which the formula has no
/// value.
const NARROW: f64 = 0.99;
/// Below this two humps may stand far apart, where the formula tells too little.
const APART: f64 = 0.6;
/// The amplitudes are looked at in steps of so many root mean squares.
const STEP: f64 = 0.1;

impl Dirlik {
    /// `regular`: crossings over peaks, `m2 / sqrt(m0 m4)`; `middle`:
    /// `m1 / m0 sqrt(m2 / m4)`. `None`: a narrow band.
    pub fn new(regular: f64, middle: f64) -> Option<Dirlik> {
        let (g, x) = (regular, middle);
        if !(g > 0.0 && g <= NARROW) {
            return None;
        }
        let d1 = 2.0 * (x - g * g) / (1.0 + g * g);
        let r = (g - x - d1 * d1) / (1.0 - g - d1 + d1 * d1);
        let d2 = (1.0 - g - d1 + d1 * d1) / (1.0 - r);
        let d3 = 1.0 - d1 - d2;
        let q = 1.25 * (g - d3 - d2 * r) / d1;
        let sound = q > 0.0 && [d1, d2, d3, q, r].iter().all(|v| v.is_finite());
        sound.then_some(Dirlik {
            d: [d1, d2, d3],
            q,
            r: r.abs(),
        })
    }

    /// How dense the amplitudes lie at `z` root mean squares, for each peak.
    fn density(&self, z: f64) -> f64 {
        let ([d1, d2, d3], q, r) = (self.d, self.q, self.r);
        let steep = match r > 0.0 {
            true => d2 * z / (r * r) * (-z * z / (2.0 * r * r)).exp(),
            false => 0.0,
        };
        (d1 / q * (-z / q).exp() + steep + d3 * z * (-z * z / 2.0).exp()).max(0.0)
    }
}

/// The damage for each peak of a stress whose amplitudes lie as `density` says.
fn each_peak(own: &PerCycle, rms: f64, highest: f64, density: impl Fn(f64) -> f64) -> f64 {
    let steps = (highest / STEP).ceil().max(1.0) as usize;
    let width = highest / steps as f64;
    let at = |i: usize| {
        let z = (i as f64 + 0.5) * width;
        density(z) * width * own.at(z * rms)
    };
    (0..steps).map(at).sum()
}

/// A random stress at one node.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Node {
    pub rms: f64,
    pub pace: f64,
    pub regular: f64,
    pub middle: f64,
}

impl Node {
    fn narrow(&self, own: &PerCycle, highest: f64) -> f64 {
        self.pace * each_peak(own, self.rms, highest, |z| z * (-z * z / 2.0).exp())
    }

    /// The damage of a second after Dirlik; where two humps may stand far apart
    /// not less than after Wirsching and Light. `on`: the same curve without
    /// an end ([`crate::random::going_on`]), for its slope.
    pub fn wide(&self, own: &PerCycle, on: &PerCycle, highest: f64) -> f64 {
        let Some(spread) = Dirlik::new(self.regular, self.middle) else {
            return self.narrow(own, highest);
        };
        let peaks = self.pace / self.regular;
        let found = peaks * each_peak(own, self.rms, highest, |z| spread.density(z));
        if self.regular >= APART {
            return found;
        }
        let narrow = self.narrow(own, highest);
        let more = Node {
            rms: 1.02 * self.rms,
            ..*self
        };
        let slope = (more.narrow(on, highest) / self.narrow(on, highest)).ln() / 1.02f64.ln();
        let band = match slope.is_finite() {
            true => crate::wirsching_light(self.regular, slope),
            false => 1.0,
        };
        found.max(narrow * band)
    }

    /// The damage of a second with a sine of the amplitude `size` and
    /// `frequency` in it. The random part counts as a narrow band.
    pub fn with_sine(&self, own: &PerCycle, highest: f64, size: f64, frequency: f64) -> f64 {
        let (a, s) = (size, self.rms);
        if s <= 1e-6 * a {
            return frequency * own.at(a);
        }
        if a == 0.0 {
            return self.narrow(own, highest);
        }
        let crossings = ((0.5 * (a * frequency).powi(2) + (s * self.pace).powi(2))
            / (0.5 * a * a + s * s))
            .sqrt();
        crossings * each_with_sine(own, a, s, highest)
    }
}

/// The damage for each crossing of a sine `a` in a random stress `s`.
fn each_with_sine(own: &PerCycle, a: f64, s: f64, highest: f64) -> f64 {
    let (from, to) = ((a - highest * s).max(0.0), a + highest * s);
    let steps = ((to - from) / (STEP * s)).ceil() as usize;
    let width = (to - from) / steps as f64;
    let at = |i: usize| {
        let r = from + (i as f64 + 0.5) * width;
        // With the exponents of both parts in one no number grows too large.
        let share = r / (s * s) * (-(r - a).powi(2) / (2.0 * s * s)).exp();
        share * bessel_0(a * r / (s * s)) * width * own.at(r)
    };
    (0..steps).map(at).sum()
}

/// The modified Bessel function `I0(x)` times `exp(-x)`.
fn bessel_0(x: f64) -> f64 {
    if x > 20.0 {
        let y = 1.0 / (8.0 * x);
        let more = 1.0 + y * (1.0 + y * (4.5 + y * (37.5 + y * 459.375)));
        return more / (TAU * x).sqrt();
    }
    let (mut sum, mut term, square) = (1.0, 1.0, 0.25 * x * x);
    for n in 1..80 {
        term *= square / f64::from(n * n);
        sum += term;
        if term < 1e-17 * sum {
            break;
        }
    }
    sum * (-x).exp()
}

/// The slopes of S-N curves a swept sine keeps its cycles for.
pub const SLOPES: [f64; 5] = [3.0, 4.0, 6.0, 9.0, 14.0];

/// Cycles at the largest stress that do as much as the whole sweep, for the
/// slope `k`, from those for [`SLOPES`].
pub fn swept_cycles(known: [f64; 5], k: f64) -> f64 {
    let k = k.clamp(SLOPES[0], SLOPES[4]);
    let i = SLOPES[1..4].iter().take_while(|s| **s < k).count();
    let part = (k / SLOPES[i]).ln() / (SLOPES[i + 1] / SLOPES[i]).ln();
    let (a, b) = (known[i], known[i + 1]);
    match a > 0.0 && b > 0.0 {
        true => a * ((b / a).ln() * part).exp(),
        false => 0.0,
    }
}

/// A sine that ran through a range of frequencies once: at each node its
/// largest stress and the cycles for each of [`SLOPES`].
#[derive(Clone, Copy, Debug)]
pub struct SweptSine<'a> {
    pub size: &'a [f64],
    pub cycles: [&'a [f64]; 5],
}

/// The damage of one sweep at each node; failure at 1.
pub fn swept_damage(
    sweep: &SweptSine,
    strength: &Strength,
    progress: &mut dyn FnMut(f64) -> bool,
) -> Result<Vec<f64>, FatigueError> {
    let count = sweep.size.len();
    let sound = |v: &[f64]| v.len() == count && v.iter().all(|x| *x >= 0.0 && x.is_finite());
    if !sound(sweep.size) || !sweep.cycles.iter().all(|c| sound(c)) {
        return Err(FatigueError::BadInput("the values of a swept sine"));
    }
    let largest = kangal_field::largest(sweep.size.iter().copied());
    let own = PerCycle::of(strength, largest, progress)?;
    let node = |n: usize| {
        let size = sweep.size[n];
        let each = own.at(size);
        match each > 0.0 {
            true => each * swept_cycles(sweep.cycles.map(|c| c[n]), own.slope(size)),
            false => 0.0,
        }
    };
    Ok((0..count).map(node).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Below, SnCurve, StressLife};

    /// `N = S^-k`: the damage is a sum of powers of the amplitudes.
    fn power(k: f64) -> PerCycle {
        let curve = SnCurve::slope(1000.0, 1e6, k, None).unwrap();
        let strength = Strength::Stress(StressLife {
            below: Below::SameSlope,
            ..StressLife::new(curve, None, None)
        });
        let mut own = PerCycle::of(&strength, 12.0, &mut |_| true).unwrap();
        (own.damage.iter_mut()).for_each(|d| *d *= 1e6 * 1000f64.powf(k));
        own
    }

    fn near(what: &str, got: f64, want: f64, part: f64) {
        assert!((got / want - 1.0).abs() < part, "{what}: {got} for {want}");
    }

    /// An even band from 10 to 100 Hz with a mean square of 1.
    #[test]
    fn an_even_band_after_dirlik() {
        let node = Node {
            rms: 1.0,
            pace: 146_070f64.sqrt() / TAU,
            regular: 0.784_894,
            middle: 0.709_697,
        };
        let own = Dirlik::new(node.regular, node.middle).unwrap();
        near("D1", own.d[0], 0.115_886, 1e-4);
        near("D2", own.d[1], 0.249_396, 1e-4);
        near("Q", own.q, 0.144_857, 1e-4);
        near("R", own.r, 0.548_308, 1e-4);
        for (k, want) in [(3.0, 197.092), (5.0, 942.817), (8.0, 18949.2)] {
            near(
                "the damage",
                node.wide(&power(k), &power(k), 9.0),
                want,
                3e-3,
            );
        }
        assert!(Dirlik::new(0.995, 0.99).is_none());
    }

    /// Four fifths from 8 to 12 Hz and one from 80 to 100 Hz: counted cycles do
    /// more than the formula says (86.33, 420.8, 9275), so the other way counts.
    #[test]
    fn two_humps_far_apart_take_the_larger_way() {
        let node = Node {
            rms: 1.0,
            pace: 41.324_730,
            regular: 0.465_562,
            middle: 0.292_914,
        };
        let spread = Dirlik::new(node.regular, node.middle).unwrap();
        for (k, formula, counted, larger) in [
            (3.0, 78.660, 86.33, 128.636),
            (5.0, 343.195, 420.8, 591.217),
            (8.0, 6857.59, 9275.0, 10505.08),
        ] {
            let own = power(k);
            let peaks = node.pace / node.regular;
            let alone = peaks * each_peak(&own, 1.0, 9.0, |z| spread.density(z));
            near("the formula", alone, formula, 4e-3);
            let taken = node.wide(&own, &own, 9.0);
            near("the larger", taken, larger, 6e-3);
            assert!(taken > counted, "{taken}");
        }
    }

    #[test]
    fn a_sine_in_noise_has_its_closed_form() {
        for (k, a, want) in [
            (4.0, 0.0, 8.0),
            (4.0, 1.0, 17.0),
            (4.0, 3.0, 161.0),
            (5.0, 0.0, 18.799_712),
            (5.0, 1.0, 46.826_072),
            (5.0, 3.0, 666.462_262),
        ] {
            near(
                "the mean power",
                each_with_sine(&power(k), a, 1.0, 9.0),
                want,
                3e-3,
            );
        }
        let node = Node {
            rms: 0.0,
            pace: 0.0,
            regular: 0.0,
            middle: 0.0,
        };
        near(
            "a sine alone",
            node.with_sine(&power(4.0), 5.0, 2.0, 50.0),
            800.0,
            1e-3,
        );
        near("Bessel", bessel_0(1.0), 0.465_759_607_6, 1e-9);
        near("on both sides", bessel_0(20.0), bessel_0(20.000_001), 1e-6);
    }

    /// One mass at 100 Hz with a damping of 2 %, from 20 to 500 Hz at an octave
    /// in a minute.
    #[test]
    fn a_sweep_does_as_much_as_these_cycles_at_its_peak() {
        let swing = |f: f64| {
            let r: f64 = f / 100.0;
            1.0 / ((1.0 - r * r).powi(2) + (0.04 * r).powi(2)).sqrt()
        };
        let known = SLOPES.map(|k| {
            let (steps, width) = (480_000, 0.001);
            let sum: f64 = (0..steps)
                .map(|i| (swing(20.0 + (f64::from(i) + 0.5) * width) / swing(100.0)).powf(k))
                .sum();
            sum * width * 60.0 / 2f64.ln()
        });
        near("for a slope of 5", swept_cycles(known, 5.0), 231.1783, 0.01);
        assert_eq!(swept_cycles(known, 3.0), known[0]);
        near(
            "beyond",
            swept_cycles(known, f64::INFINITY),
            known[4],
            1e-12,
        );
    }
}
