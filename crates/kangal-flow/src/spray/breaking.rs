// SPDX-License-Identifier: AGPL-3.0-or-later
//! How drops break in fast gas: by the waves the gas draws on them (R. D. Reitz 1987), and by
//! those that grow when they are slowed hard (M. A. Patterson, R. D. Reitz 1998). The numbers
//! are those public flow programs use.

use super::Liquid;
use glam::DVec3;

/// Below this Weber number, by the radius, nothing is stripped. Twelve by the diameter.
const HOLDS: f64 = 6.0;
const CHILD: f64 = 0.61;
const SLOW: f64 = 40.0;
const WAVE: f64 = 0.1;
const WAITS: f64 = 1.0;

/// How the gas strips a drop.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sheds {
    /// Of the gas, by the radius of the drop.
    pub weber: f64,
    pub ohnesorge: f64,
    pub taylor: f64,
    /// How fast the waves grow, 1/s, and how long they are, m.
    pub grows: f64,
    pub wave: f64,
    /// The diameter of what comes off, m; the drop shrinks towards it in this time, s.
    pub child: f64,
    pub lasts: f64,
}

/// Of a drop of `diameter` m and `density` that the gas passes at `slip` m/s; `None`: it holds.
pub fn sheds(liquid: &Liquid, density: f64, gas: f64, diameter: f64, slip: f64) -> Option<Sheds> {
    let r = 0.5 * diameter;
    let own = Waves::of(liquid, density, gas, diameter, slip);
    let thick = 1.0 + 0.45 * own.ohnesorge.sqrt();
    let grows = (0.34 + 0.38 * own.weber.powf(1.5))
        / ((1.0 + own.ohnesorge) * (1.0 + 1.4 * own.taylor.powf(0.6)))
        * (liquid.tension / (density * r.powi(3))).sqrt();
    let wave = 9.02 * r * thick * (1.0 + 0.4 * own.taylor.powf(0.7))
        / (1.0 + 0.865 * own.weber.powf(1.67)).powf(0.6);
    let out = Sheds {
        weber: own.weber,
        ohnesorge: own.ohnesorge,
        taylor: own.taylor,
        grows,
        wave,
        child: 2.0 * CHILD * wave,
        lasts: 3.726 * SLOW * r / (grows * wave),
    };
    (own.weber > HOLDS && out.child < diameter).then_some(out)
}

struct Waves {
    weber: f64,
    ohnesorge: f64,
    taylor: f64,
}

impl Waves {
    fn of(liquid: &Liquid, density: f64, gas: f64, diameter: f64, slip: f64) -> Waves {
        let r = 0.5 * diameter;
        let weber = gas * slip * slip * r / liquid.tension;
        // As the number of the liquid over its Reynolds number: the speed falls out.
        let ohnesorge = liquid.viscosity / (density * r * liquid.tension).sqrt();
        Waves {
            weber,
            ohnesorge,
            taylor: ohnesorge * weber.sqrt(),
        }
    }
}

/// How long the waves on a drop are that is slowed by `pull` m/s² along its way, m, and how
/// long they need to tear it, s.
pub fn falls_apart(liquid: &Liquid, density: f64, gas: f64, pull: f64) -> Option<[f64; 2]> {
    let h = pull.abs() * (density - gas);
    if h.is_nan() || h <= 0.0 {
        return None;
    }
    let grows =
        (2.0 * h.powf(1.5) / (3.0 * (3.0 * liquid.tension).sqrt() * (gas + density))).sqrt();
    let number = (h / (3.0 * liquid.tension)).sqrt();
    Some([
        2.0 * std::f64::consts::PI * WAVE / number,
        WAITS / grows.max(f64::MIN_POSITIVE),
    ])
}

/// What slows a drop along its way, m/s²: weight, and the drag that would stop it in `settles` s.
pub(super) fn slowing(weight: DVec3, slip: DVec3, settles: f64, velocity: DVec3) -> f64 {
    (weight + slip / settles).dot(velocity.normalize_or_zero())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn water_in_fast_air() {
        let of = |d, slip| sheds(&Liquid::WATER, 997.0, 1.2, d, slip);
        let s = of(200e-6, 100.0).unwrap();
        let near = |a: f64, b: f64| assert!((a / b - 1.0).abs() < 2e-3, "{a} {b}");
        near(s.weber, 16.484);
        near(s.ohnesorge, 0.01045);
        near(s.taylor, 0.04241);
        near(s.grows, 1.801e5);
        near(s.wave, 6.44e-5);
        near(s.child, 7.857e-5);
        near(s.lasts, 1.285e-3);
        assert_eq!(of(100e-6, 30.0), None);
    }

    #[test]
    fn the_harder_it_is_slowed_the_shorter_the_waves() {
        let of = |pull| falls_apart(&Liquid::WATER, 997.0, 1.2, pull).unwrap();
        let (slow, fast) = (of(1e5), of(4e5));
        assert!((slow[0] / fast[0] - 2.0).abs() < 1e-9 && fast[1] < slow[1]);
        assert_eq!(falls_apart(&Liquid::WATER, 997.0, 1.2, 0.0), None);
    }
}
