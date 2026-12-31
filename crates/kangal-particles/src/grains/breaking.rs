// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which grains break by the blows they get, and into what sizes
//! (docs/design/bulk-grains-in-depth.md): L. M. Tavares, KONA Powder and
//! Particle Journal 39 (2022). A grain that broke is counted once and goes on
//! whole: what its pieces do to each other is not followed.

use crate::error::ParticleError;
use crate::random::Chance;
use std::f64::consts::{PI, SQRT_2, TAU};

/// A stone, as drop tests tell it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stone {
    /// J/kg that breaks half of large grains.
    pub energy: f64,
    /// Smaller grains are harder: `1 + (size / d)^power`, m.
    pub size: f64,
    pub power: f64,
    /// How far the strengths of grains of one size lie apart: the deviation of
    /// their logarithm.
    pub spread: f64,
    /// At most so much of the pieces is finer than a tenth, %, and how fast it
    /// comes there.
    pub finest: f64,
    pub grows: f64,
    /// How many blows that are too weak it stands: 1.5 to 8.
    pub tires: f64,
}

impl Stone {
    /// The middle strength of grains of size `d`, m: J/kg.
    pub fn middle(&self, d: f64) -> f64 {
        self.energy * (1.0 + (self.size / d).powf(self.power))
    }

    /// The part of grains of size `d` a blow of `energy` J/kg breaks.
    pub fn broken(&self, energy: f64, d: f64) -> f64 {
        if energy <= 0.0 {
            return 0.0;
        }
        let x = (energy / self.middle(d)).ln() / (SQRT_2 * self.spread);
        0.5 * (1.0 + erf(x))
    }

    /// % of the pieces that are finer than a tenth of the grain.
    pub fn tenth(&self, energy: f64, d: f64) -> f64 {
        self.finest * (1.0 - (-self.grows * energy / self.middle(d)).exp())
    }

    /// The strength of grain `id`, J/kg.
    pub(super) fn strength(&self, d: f64, seed: u64, id: u32) -> f64 {
        let mut chance = Chance::new(seed ^ (u64::from(id) << 20) ^ 0x5bd1);
        // From 0 without 0, for the logarithm.
        let (a, b) = (1.0 - chance.part(), chance.part());
        let even = (-2.0 * a.ln()).sqrt() * (TAU * b).cos();
        self.middle(d) * (self.spread * even).exp()
    }

    /// What is left of a strength after a blow of `part` of it, 0 to 1.
    pub fn left(&self, part: f64) -> f64 {
        let c = self.tires;
        let mut lost = 0.0f64;
        for _ in 0..50 {
            lost = (2.0 * c / (2.0 * c - 5.0 * lost + 5.0) * part).powf(0.4 * c);
        }
        (1.0 - lost).max(0.0)
    }

    pub(super) fn check(&self) -> Result<(), ParticleError> {
        let above = [self.energy, self.size, self.power, self.spread, self.grows];
        let good = above.iter().all(|v| v.is_finite() && *v > 0.0)
            && self.finest > 0.0
            && self.finest <= 100.0
            && (1.0..=20.0).contains(&self.tires);
        match good {
            true => Ok(()),
            false => ParticleError::input("the values of the stone cannot be used"),
        }
    }
}

/// A grain that broke.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Broken {
    /// s.
    pub time: f64,
    /// kg and m.
    pub mass: f64,
    pub size: f64,
    /// % finer than a tenth of it.
    pub tenth: f64,
}

/// n, α and β: the part finer than size / n is the beta function of t₁₀.
const FINER: [[f64; 3]; 7] = [
    [1.2, 0.448, 10.508],
    [1.5, 0.706, 7.913],
    [2.0, 0.959, 5.780],
    [4.0, 1.105, 2.619],
    [25.0, 0.981, 0.524],
    [50.0, 0.956, 0.339],
    [75.0, 0.934, 0.255],
];

/// % of the pieces finer than the grain by `n`, when `tenth` % are finer than
/// a tenth. Between the measured n by the logarithm, beyond them in
/// proportion.
pub fn finer(tenth: f64, n: f64) -> f64 {
    if n <= 1.0 {
        return 100.0;
    }
    let mut known: Vec<[f64; 2]> = vec![[1.0, 100.0]];
    known.extend(FINER.map(|[n, a, b]| [n, 100.0 * beta_part(a, b, tenth / 100.0)]));
    known.push([10.0, tenth]);
    known.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let last = known[known.len() - 1];
    if n >= last[0] {
        return last[1] * last[0] / n;
    }
    let k = known.partition_point(|p| p[0] <= n);
    let ([n0, t0], [n1, t1]) = (known[k - 1], known[k]);
    t0 + (t1 - t0) * (n / n0).ln() / (n1 / n0).ln()
}

/// kg of the pieces that are finer than `size`, m.
pub fn pieces_finer(all: &[Broken], size: f64) -> f64 {
    let of = |b: &Broken| b.mass * finer(b.tenth, b.size / size) / 100.0;
    all.iter().map(of).sum()
}

/// By its series, whose terms are all above 0.
fn erf(x: f64) -> f64 {
    let size = x.abs();
    if size > 6.0 {
        return x.signum();
    }
    let (mut term, mut sum) = (size, size);
    for n in 1..200 {
        term *= 2.0 * size * size / f64::from(2 * n + 1);
        sum += term;
        if term < 1e-17 * sum {
            break;
        }
    }
    x.signum() * (2.0 / PI.sqrt() * (-size * size).exp() * sum).min(1.0)
}

/// The logarithm of the gamma function above 0, by Stirling's series from 10 on.
fn ln_gamma(x: f64) -> f64 {
    let (mut x, mut below) = (x, 0.0);
    while x < 10.0 {
        below += x.ln();
        x += 1.0;
    }
    let y = 1.0 / (x * x);
    let more = (1.0 / 12.0 - y * (1.0 / 360.0 - y * (1.0 / 1260.0 - y / 1680.0))) / x;
    (x - 0.5) * x.ln() - x + 0.5 * TAU.ln() + more - below
}

/// The part of the beta function up to `x`, 0 to 1, by its continued fraction.
fn beta_part(a: f64, b: f64, x: f64) -> f64 {
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    // The fraction is quick on this side only.
    if x > (a + 1.0) / (a + b + 2.0) {
        return 1.0 - beta_part(b, a, 1.0 - x);
    }
    let front = ln_gamma(a + b) - ln_gamma(a) - ln_gamma(b) + a * x.ln() + b * (1.0 - x).ln();
    let safe = |v: f64| if v.abs() < 1e-300 { 1e-300 } else { v };
    let mut c = 1.0;
    let mut d = 1.0 / safe(1.0 - (a + b) * x / (a + 1.0));
    let mut whole = d;
    for m in 1..300 {
        let m = f64::from(m);
        let even = m * (b - m) * x / ((a + 2.0 * m - 1.0) * (a + 2.0 * m));
        let odd = -(a + m) * (a + b + m) * x / ((a + 2.0 * m) * (a + 2.0 * m + 1.0));
        let mut change = 1.0;
        for k in [even, odd] {
            d = 1.0 / safe(1.0 + k * d);
            c = safe(1.0 + k / c);
            change = c * d;
            whole *= change;
        }
        if (change - 1.0).abs() < 1e-15 {
            break;
        }
    }
    front.exp() * whole / a
}

#[cfg(test)]
mod tests {
    use super::*;

    const QUARTZ: Stone = Stone {
        energy: 43.4,
        size: 3.48e-3,
        power: 1.61,
        spread: 0.4,
        finest: 38.8,
        grows: 0.018,
        tires: 5.0,
    };

    #[test]
    fn quartz_breaks_as_told() {
        let near = |got: f64, want: f64, within: f64| {
            assert!((got - want).abs() < within, "{got} for {want}");
        };
        near(QUARTZ.middle(3e-3), 98.514_65, 1e-4);
        for (energy, want) in [(50.0, 4.499), (100.0, 51.492), (200.0, 96.166)] {
            near(100.0 * QUARTZ.broken(energy, 3e-3), want, 1e-3);
        }
        near(QUARTZ.tenth(100.0, 3e-3), 0.702_49, 1e-5);
        near(QUARTZ.tenth(1000.0, 3e-3), 6.479_35, 1e-5);
        near(1.0 - QUARTZ.left(0.5), 0.120_614_8, 1e-7);
        for (n, want) in [
            (1.2, 97.25),
            (1.5, 89.61),
            (2.0, 73.85),
            (4.0, 39.87),
            (10.0, 20.0),
            (25.0, 11.45),
            (50.0, 8.00),
            (75.0, 6.41),
        ] {
            near(finer(20.0, n), want, 0.006);
        }
        near(finer(20.0, 150.0), 3.205, 0.003);
    }

    #[test]
    fn strengths_lie_around_the_middle_one() {
        let all = 20_000u32;
        let weak = |e: f64| {
            let own = (0..all).filter(|id| QUARTZ.strength(3e-3, 1, *id) < e);
            own.count() as f64 / f64::from(all)
        };
        for energy in [50.0, 100.0, 150.0] {
            let want = QUARTZ.broken(energy, 3e-3);
            assert!((weak(energy) - want).abs() < 0.015, "{energy}");
        }
    }
}
