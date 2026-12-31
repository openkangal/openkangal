// SPDX-License-Identifier: AGPL-3.0-or-later
//! How much room a plastic takes over pressure and temperature: the equation
//! of Tait in two domains (docs/design/moulding.md, "The melt").

/// The factor of Tait, the same for all polymers.
const C: f64 = 0.0894;

/// Volumes in cm³/g, pressures in MPa, temperatures in K.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Volume {
    /// `b1` to `b4` of the melt.
    pub melt: [f64; 4],
    /// The same of the solid.
    pub solid: [f64; 4],
    /// `b5`, `b6`: the temperature between them and how it rises with
    /// pressure, K/MPa.
    pub turns: [f64; 2],
    /// `b7`, `b8`, `b9`: what crystals take away; all 0 for others.
    pub crystals: [f64; 3],
}

impl Volume {
    fn branch(b: &[f64; 4], above: f64, p: f64) -> f64 {
        let holds = b[2] * (-b[3] * above).exp();
        (b[0] + b[1] * above) * (1.0 - C * (p / holds).ln_1p())
    }

    /// cm³/g. Crystals form at the transition, and a solid with them never
    /// takes more room than its melt: some fits cross close to it. Without
    /// crystals the two lines are followed to where they meet, or the plastic
    /// would grow by a jump as it freezes under pressure; that is within some
    /// kelvins of `b5 + b6 p`.
    pub fn at(&self, kelvin: f64, pressure: f64) -> f64 {
        let p = pressure.max(0.0);
        let above = kelvin - self.turns[0];
        let melt = Volume::branch(&self.melt, above, p);
        let [b7, b8, b9] = self.crystals;
        let solid = Volume::branch(&self.solid, above, p);
        if b7 == 0.0 {
            return melt.max(solid);
        }
        match above > self.turns[1] * p {
            true => melt,
            false => melt.min(solid + b7 * (b8 * above - b9 * p).exp()),
        }
    }

    /// g/cm³.
    pub fn density(&self, kelvin: f64, pressure: f64) -> f64 {
        1.0 / self.at(kelvin, pressure)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Polystyrene and polypropylene of Padilha Júnior and others (2015).
    fn polystyrene() -> Volume {
        Volume {
            melt: [0.9767, 0.000506, 154.65, 0.0030],
            solid: [0.9748, 0.000213, 275.87, 0.0018],
            turns: [370.86, 0.3924],
            crystals: [0.0; 3],
        }
    }

    #[test]
    fn densities_are_those_of_the_handbooks() {
        let v = polystyrene();
        assert!((v.density(293.15, 0.0) - 1.05).abs() < 0.01);
        assert!((v.density(500.0, 0.0) - 0.96).abs() < 0.01);
        // Pressed by 100 MPa the melt gives way by some percent.
        let pressed = v.density(500.0, 100.0) / v.density(500.0, 0.0);
        assert!((1.03..1.09).contains(&pressed), "{pressed}");
    }

    /// More pressure never makes it larger, and without crystals nothing
    /// jumps.
    #[test]
    fn pressure_only_makes_it_smaller() {
        let v = polystyrene();
        for t in 290..520 {
            let t = f64::from(t);
            for p in 0..150 {
                let p = f64::from(p);
                assert!(v.at(t, p + 1.0) < v.at(t, p), "{t} {p}");
                assert!((v.at(t + 1.0, p) - v.at(t, p)).abs() < 1e-3, "{t} {p}");
            }
        }
    }

    #[test]
    fn a_solid_takes_no_more_room_than_its_melt() {
        let v = Volume {
            melt: [1.3082, 0.0010, 66.84, 0.0048],
            solid: [1.1804, 0.000517, 110.82, 0.0064],
            turns: [452.86, 0.0057],
            crystals: [0.3644, 0.1429, 0.1133],
        };
        let mut last = v.at(300.0, 0.1);
        for t in 301..520 {
            let own = v.at(f64::from(t), 0.1);
            assert!(own >= last - 1e-9, "{t}: {own} after {last}");
            last = own;
        }
        assert!((v.density(296.0, 0.1) - 0.9).abs() < 0.02);
    }
}
