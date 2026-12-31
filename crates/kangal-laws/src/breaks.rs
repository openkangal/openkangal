// SPDX-License-Identifier: AGPL-3.0-or-later
//! How far a stress is from breaking stuff that does not yield: concrete over
//! all states of stress, wood by two limits, glass by its chance. Design:
//! `docs/design/special-laws.md`, "Judged after a linear study".

use crate::pulls::split;
use crate::six::{double, trace, Six};

/// The strengths of concrete, all above zero, MPa.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ConcreteStrength {
    pub push: f64,
    pub pull: f64,
    /// Pressed two ways at once.
    pub both: f64,
}

impl ConcreteStrength {
    /// Pressed two ways it bears so much more where nothing is measured.
    pub const BOTH: f64 = 1.16;

    pub fn is_usable(&self) -> bool {
        let all = [self.push, self.pull, self.both];
        crate::positive(&all) && self.pull < self.push && self.both > self.push
    }

    /// How far the surface is from round, and its slope.
    fn form(&self) -> [f64; 2] {
        let (c, t, b) = (self.push, self.pull, self.both);
        let x = t / b * (b * b - c * c) / (c * c - t * t);
        let e = (1.0 + x) / (2.0 - x);
        [e, 3.0 * (c * c - t * t) / (c * t) * e / (e + 1.0)]
    }

    /// How many times larger the stress could be before it breaks (Menetrey
    /// and Willam 1995); endless when it never does.
    pub fn reserve(&self, s: &Six) -> f64 {
        let [e, slope] = self.form();
        let mean = trace(s) / 3.0;
        let shape: Six = std::array::from_fn(|k| if k < 3 { s[k] - mean } else { s[k] });
        let second = 0.5 * double(&shape, &shape);
        let rho = (2.0 * second).sqrt();
        let round = if second > 0.0 {
            let [a, b, c] = split(&shape).sizes;
            let q = (3.0 * second).sqrt();
            let three = (13.5 * a * b * c / (q * q * q)).clamp(-1.0, 1.0);
            let cos = (three.acos() / 3.0).cos();
            let open = 1.0 - e * e;
            let two = 2.0 * e - 1.0;
            let root = (4.0 * open * cos * cos + 5.0 * e * e - 4.0 * e)
                .max(0.0)
                .sqrt();
            (4.0 * open * cos * cos + two * two) / (2.0 * open * cos + two * root)
        } else {
            0.0
        };
        // a r² + b r = 1
        let a = 1.5 * (rho / self.push).powi(2);
        let b = slope * (rho * round / (6f64.sqrt() * self.push) + mean / self.push);
        let below = b + (b * b + 4.0 * a).sqrt();
        match below > 0.0 {
            true => 2.0 / below,
            false => f64::INFINITY,
        }
    }
}

/// The strengths of wood, x along the grain, all above zero, MPa.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WoodStrength {
    /// Along the grain: pulled, pressed.
    pub along: [f64; 2],
    /// Across it: pulled, pressed.
    pub across: [f64; 2],
    /// Sheared along the grain, and across it.
    pub shear: [f64; 2],
}

impl WoodStrength {
    /// How many times larger the stress in the axes of the wood could be
    /// before it breaks along or across its grain.
    pub fn reserve(&self, s: &Six) -> f64 {
        let [s1, s2, s3, s23, s13, s12] = *s;
        let [along, across] = self.shear;
        let x = if s1 > 0.0 {
            self.along[0]
        } else {
            self.along[1]
        };
        let sum = s2 + s3;
        let y = if sum > 0.0 {
            self.across[0]
        } else {
            self.across[1]
        };
        let one = (s1 / x).powi(2) + (s12 * s12 + s13 * s13) / (along * along);
        let two = (sum / y).powi(2) + (s23 * s23 - s2 * s3) / (across * across);
        // Pressed across from both sides alike it may never break.
        let of = |v: f64| {
            if v > 0.0 {
                1.0 / v.sqrt()
            } else {
                f64::INFINITY
            }
        };
        of(one).min(of(two))
    }
}

/// How glass breaks: a strength for a skin of an area under a load that
/// stands for a time, and how it scatters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlassStrength {
    /// At this pull 63 % of the pieces break, MPa.
    pub strength: f64,
    /// Of the pieces tested, mm².
    pub area: f64,
    /// How long their load stood, s.
    pub seconds: f64,
    /// The larger, the less it scatters (Weibull).
    pub scatter: f64,
    /// How fast it tires: life goes as the stress to minus this.
    pub tires: f64,
    /// The push of toughened glass in its skin, above zero, MPa.
    pub toughened: f64,
}

impl GlassStrength {
    pub fn is_usable(&self) -> bool {
        let all = [
            self.strength,
            self.area,
            self.seconds,
            self.scatter,
            self.tires,
        ];
        crate::positive(&all) && self.toughened >= 0.0 && self.toughened.is_finite()
    }

    /// The even pull on the area tested that does as much as `skin`: pulls,
    /// each with the area it stands on. 0: nothing pulls.
    fn even(&self, skin: impl Iterator<Item = [f64; 2]> + Clone) -> f64 {
        let own = |[pull, _]: [f64; 2]| (pull - self.toughened).max(0.0);
        let most = kangal_field::largest(skin.clone().map(own));
        // Written so that a pull that is no number goes on.
        if most == 0.0 {
            return 0.0;
        }
        let sum: f64 = skin
            .map(|at| (own(at) / most).powf(self.scatter) * at[1])
            .sum();
        most * (sum / self.area).powf(1.0 / self.scatter)
    }

    /// The chance, 0 to 1, that a skin under these pulls (MPa, each with its
    /// area in mm²) breaks within `seconds`.
    pub fn chance(&self, skin: impl Iterator<Item = [f64; 2]> + Clone, seconds: f64) -> f64 {
        let tired = (seconds / self.seconds).powf(1.0 / self.tires);
        let part = tired * self.even(skin) / self.strength;
        -(-part.powf(self.scatter)).exp_m1()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(got: f64, want: f64, part: f64) {
        assert!((got / want - 1.0).abs() <= part, "{got} is not {want}");
    }

    fn concrete() -> ConcreteStrength {
        ConcreteStrength {
            push: 30.0,
            pull: 3.0,
            both: 1.16 * 30.0,
        }
    }

    #[test]
    fn concrete_breaks_at_its_strengths() {
        let c = concrete();
        let [e, slope] = c.form();
        near(e, 0.522_915_341, 1e-8);
        near(slope, 10.197_931_035, 1e-9);
        let along = |x: f64, y: f64, z: f64| c.reserve(&[x, y, z, 0.0, 0.0, 0.0]);
        near(along(-15.0, 0.0, 0.0), 2.0, 1e-9);
        near(along(1.0, 0.0, 0.0), 3.0, 1e-9);
        near(along(-34.8, -34.8, 0.0), 1.0, 1e-9);
        // Held from the sides by 5 MPa.
        near(along(-54.291_882, -5.0, -5.0), 1.0, 1e-7);
        assert_eq!(along(-9.0, -9.0, -9.0), f64::INFINITY);
        assert_eq!(along(0.0, 0.0, 0.0), f64::INFINITY);
    }

    /// Pine, wet: FHWA-HRT-04-097. Pressed and pulled at an angle to its
    /// grain.
    #[test]
    fn wood_is_weakest_across_its_grain() {
        let pine = WoodStrength {
            along: [85.2, 21.2],
            across: [2.1, 4.1],
            shear: [9.1, 12.7],
        };
        let at = |degrees: f64, s: f64| {
            let (sin, cos) = degrees.to_radians().sin_cos();
            let own = [s * cos * cos, s * sin * sin, 0.0, 0.0, 0.0, s * sin * cos];
            pine.reserve(&own)
        };
        let pressed = [21.2, 19.2749, 16.4, 8.2, 4.1];
        let pulled = [85.2, 31.3492, 8.4, 4.2, 2.1];
        for (k, degrees) in [0.0, 15.0, 30.0, 45.0, 90.0].into_iter().enumerate() {
            near(at(degrees, -1.0), pressed[k], 1e-5);
            near(at(degrees, 1.0), pulled[k], 1e-5);
        }
    }

    #[test]
    fn glass_bears_less_for_longer_and_larger() {
        let glass = GlassStrength {
            strength: 70.0,
            area: 1e4,
            seconds: 60.0,
            scatter: 7.0,
            tires: 16.0,
            toughened: 0.0,
        };
        let chance =
            |pull: f64, area: f64, seconds: f64| glass.chance([[pull, area]].into_iter(), seconds);
        near(chance(70.0, 1e4, 60.0), 1.0 - (-1f64).exp(), 1e-12);
        let years = 10.0 * 365.25 * 86_400.0;
        near(
            chance(70.0 * 0.380_137, 1e4, years),
            chance(70.0, 1e4, 60.0),
            1e-4,
        );
        near(
            chance(70.0 * 0.517_947, 1e6, 60.0),
            chance(70.0, 1e4, 60.0),
            1e-4,
        );
        assert_eq!(chance(-20.0, 1e4, 60.0), 0.0);
        // Its own push takes the pull away.
        let tough = GlassStrength {
            toughened: 90.0,
            ..glass
        };
        assert_eq!(tough.chance([[80.0, 1e4]].into_iter(), 60.0), 0.0);
    }
}
