// SPDX-License-Identifier: AGPL-3.0-or-later
//! Large, soft grains that stick: they press each other flat, and hold
//! together until they are pulled apart by more than they touched
//! (docs/design/bulk-grains-in-depth.md). K. L. Johnson, K. Kendall, A. D.
//! Roberts, Proc. R. Soc. A 324 (1971), by the radius of the contact.

use std::f64::consts::PI;

/// Two bodies of one curvature.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Soft {
    /// m, 1/r = 1/r₁ + 1/r₂.
    radius: f64,
    /// Pa, of both together.
    young: f64,
    /// J/m², to part them.
    work: f64,
}

/// How far apart atoms are, m.
const ATOMS: f64 = 0.3e-9;

/// Whether this law fits better than a constant pull (above about 1): large
/// and soft against small and hard. D. Tabor, J. Colloid Interface Sci. 58
/// (1977). The border is not sharp.
pub fn softness(radius: f64, young: f64, work: f64) -> f64 {
    (radius * work * work / (young * young * ATOMS.powi(3))).cbrt()
}

/// The work to give to grains that are computed `softer` times as soft as they
/// are, so that blows hold them as before: what holds goes with
/// `w^(5/3) E^(-2/3)`.
pub fn work_when_softened(work: f64, softer: f64) -> f64 {
    work / softer.powf(0.4)
}

impl Soft {
    pub fn new(radius: f64, young: f64, work: f64) -> Soft {
        Soft {
            radius,
            young,
            work,
        }
    }

    /// The largest pull, N.
    pub fn most(&self) -> f64 {
        1.5 * PI * self.work * self.radius
    }

    /// The radius of the contact at rest, m.
    pub fn at_rest(&self) -> f64 {
        (9.0 * PI * self.work * self.radius.powi(2) / (2.0 * self.young)).cbrt()
    }

    /// That at which they let go.
    fn least(&self) -> f64 {
        self.at_rest() / 36f64.cbrt()
    }

    /// How far apart they are when they let go, m.
    pub fn reach(&self) -> f64 {
        self.at_rest().powi(2) / (2.0 * 6f64.cbrt() * self.radius)
    }

    fn depth(&self, a: f64) -> f64 {
        a * a / self.radius - (2.0 * PI * a * self.work / self.young).sqrt()
    }

    /// The radius of the contact at this overlap, looked for from `from` on;
    /// `None` once they have let go.
    pub fn contact(&self, depth: f64, from: f64) -> Option<f64> {
        if depth < -self.reach() {
            return None;
        }
        let least = self.least();
        let bend = 0.5 * (2.0 * PI * self.work / self.young).sqrt();
        // From above it comes down on the root without passing it.
        let above = (self.radius * depth.max(0.0)).sqrt() + 1.5 * self.at_rest();
        let mut a = if from > least { from } else { above };
        for _ in 0..80 {
            let slope = 2.0 * a / self.radius - bend / a.sqrt();
            let next = a - (self.depth(a) - depth) / slope;
            let next = match next.is_finite() && next < 2.0 * above {
                true => next.max(0.5 * (a + least)),
                false => above,
            };
            let done = (next - a).abs() <= 1e-13 * a;
            a = next;
            if done {
                break;
            }
        }
        Some(a)
    }

    /// N; above 0 it pushes.
    pub fn force(&self, a: f64) -> f64 {
        4.0 * self.young * a.powi(3) / (3.0 * self.radius)
            - (8.0 * PI * self.work * self.young * a.powi(3)).sqrt()
    }

    /// What the contact holds in store, J; 0 for two bodies apart, below 0
    /// where they hold together.
    pub fn stored(&self, a: f64) -> f64 {
        let c = (8.0 * PI * self.work * self.young).sqrt();
        8.0 * self.young * a.powi(5) / (15.0 * self.radius.powi(2))
            - 2.0 * c / (3.0 * self.radius) * a.powf(3.5)
            + PI * self.work * a * a
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 5 MPa, 0.5 mm, 0.1 J/m²: worked out by a second program.
    #[test]
    fn the_pull_is_that_of_the_known_law() {
        let s = Soft::new(0.5e-3, 5e6, 0.1);
        let near = |got: f64, want: f64| {
            assert!((got / want - 1.0).abs() < 1e-6, "{got:e} for {want:e}");
        };
        near(s.most(), 2.356_194e-4);
        near(s.at_rest(), 41.347_01e-6);
        near(s.depth(s.at_rest()), 1.139_717e-6);
        near(s.reach(), 0.940_815_6e-6);
        near(s.force(s.least()), -1.308_997e-4);
        for (depth, a, force) in [
            (0.0, 0.0, -2.094_395e-4),
            (2e-6, 47.075_57e-6, 2.460_139e-4),
            (1e-5, 81.224_49e-6, 4.549_970e-3),
        ] {
            for from in [0.0, 41e-6, 100e-6] {
                let own = s.contact(depth, from).unwrap();
                if a > 0.0 {
                    near(own, a);
                }
                near(s.force(own), force);
            }
        }
        assert!(s.contact(-0.95e-6, 40e-6).is_none());
        // What is stored is the way times the force.
        let (a, b) = (30e-6, 60e-6);
        let n = 20_000;
        let mut work = 0.0;
        for i in 0..n {
            let at = |k: f64| a + (b - a) * (i as f64 + k) / n as f64;
            work += s.force(at(0.5)) * (s.depth(at(1.0)) - s.depth(at(0.0)));
        }
        near(s.stored(b) - s.stored(a), work);
        // From rest to letting go.
        let own = s.stored(s.least()) - s.stored(s.at_rest());
        let want = 1.542_59 * s.most() * s.reach();
        assert!((own / want - 1.0).abs() < 1e-4, "{own:e} for {want:e}");
    }

    #[test]
    fn small_hard_grains_do_not_need_it() {
        assert!(softness(1e-6, 1e11, 0.05) < 1.0);
        assert!(softness(1e-3, 5e6, 0.1) > 100.0);
        assert!((work_when_softened(0.1, 32.0) - 0.025).abs() < 1e-12);
    }
}
