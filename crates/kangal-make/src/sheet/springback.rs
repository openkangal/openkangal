// SPDX-License-Identifier: AGPL-3.0-or-later
//! How far a bend opens when it is let go (docs/design/sheet-order.md,
//! "Angle to bend to"): a strip bent evenly, elastic in the middle and
//! plastic outside, without hardening.
//!
//! ```text
//! x = r Y / (E T)          r: the middle layer under load
//! r / r_free = 1 - 3 x + 4 x^3
//! turn under load = turn wanted / (1 - 3 x + 4 x^3)
//! ```

/// What the metal answers with, MPa.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spring {
    /// Where it starts to yield.
    pub strength: f64,
    /// Young's modulus.
    pub stiffness: f64,
}

impl Spring {
    /// `None`: a value is not known.
    pub fn new(strength: f64, stiffness: f64) -> Option<Spring> {
        let good = |v: f64| v.is_finite() && v > 0.0;
        (good(strength) && good(stiffness)).then_some(Spring {
            strength,
            stiffness,
        })
    }

    /// The same metal in a bend much wider than thick, which cannot become
    /// narrower: E / (1 - v^2) and 2 Y / sqrt 3.
    pub fn wide(self, poisson: f64) -> Spring {
        Spring {
            strength: 2.0 * self.strength / 3f64.sqrt(),
            stiffness: self.stiffness / (1.0 - poisson * poisson),
        }
    }

    /// The part of the turn that stays when a bend of radius `r` (middle
    /// layer, under load) is let go; `None`: it is elastic and springs back
    /// whole.
    pub fn stays(&self, r: f64, thickness: f64) -> Option<f64> {
        let x = r * self.strength / (self.stiffness * thickness);
        (x < 0.5).then(|| 1.0 - 3.0 * x + 4.0 * x.powi(3))
    }

    /// The radius of the middle layer under load that leaves `free`.
    pub fn loaded(&self, free: f64, thickness: f64) -> Option<f64> {
        let c = self.strength / (self.stiffness * thickness);
        let mut r = free;
        for _ in 0..60 {
            let x = c * r;
            // r = free (1 - 3 x + 4 x^3): one root, the left side grows
            // faster than the right falls.
            let off = r - free * (1.0 - 3.0 * x + 4.0 * x.powi(3));
            let slope = 1.0 + free * c * (3.0 - 12.0 * x * x);
            let step = off / slope;
            r = (r - step).clamp(0.0, 0.5 / c);
            if step.abs() < 1e-12 * free {
                break;
            }
        }
        (c * r < 0.5).then_some(r)
    }

    /// The turn (radians) to bend to for `turn` at the inner radius `inside`
    /// after letting go.
    pub fn turn_to(&self, turn: f64, inside: f64, thickness: f64) -> Option<f64> {
        let r = self.loaded(inside + 0.5 * thickness, thickness)?;
        Some(turn / self.stays(r, thickness)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64, within: f64) {
        assert!((a - b).abs() < within, "{a} {b}");
    }

    /// T 2. The moments were summed over the thickness for the check.
    #[test]
    fn a_bend_springs_back_as_worked_out_by_hand() {
        for (r, y, e, stays) in [
            (5.0, 300.0, 210_000.0, 0.989_285_90),
            (5.0, 250.0, 70_000.0, 0.973_217_13),
            (50.0, 300.0, 210_000.0, 0.893_039_36),
        ] {
            let of = Spring::new(y, e).unwrap().stays(r, 2.0).unwrap();
            close(of, stays, 1e-8);
        }
        let steel = Spring::new(300.0, 210_000.0).unwrap();
        close(90.0 / steel.stays(5.0, 2.0).unwrap(), 90.974_712, 1e-5);
    }

    #[test]
    fn the_radius_under_load_leaves_the_one_wanted() {
        let steel = Spring::new(300.0, 210_000.0).unwrap();
        for free in [3.0, 50.0, 300.0] {
            let r = steel.loaded(free, 2.0).unwrap();
            close(r / steel.stays(r, 2.0).unwrap(), free, 1e-8 * free);
        }
        // What only bends elastically cannot be given a bend.
        assert!(steel.stays(800.0, 2.0).is_none());
        assert!(Spring::new(0.0, 210_000.0).is_none());
    }
}
