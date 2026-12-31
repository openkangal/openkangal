// SPDX-License-Identifier: AGPL-3.0-or-later
//! The face of an exchanger that air passes, such as a radiator
//! (docs/design/cooling-items.md, "Exchanger faces").

/// Cut into strips one after the other along the way of the liquid. The
/// liquid is mixed over the depth, the air is not.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Core {
    /// Of all strips together, W/K.
    pub passes: f64,
    /// What the liquid carries, W/K, and how warm it enters.
    pub liquid: f64,
    pub enters: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CoreHeat {
    /// W from the liquid to the air.
    pub heat: f64,
    /// The liquid leaves with.
    pub leaves: f64,
    /// Of each strip, the temperature of the air behind it.
    pub air: Vec<f64>,
}

impl Core {
    /// `air`: for each strip what its air carries, W/K, and how warm it comes.
    pub fn heat(&self, air: &[[f64; 2]]) -> CoreHeat {
        let own = self.passes / air.len() as f64;
        let mut liquid = self.enters;
        let mut out = CoreHeat {
            heat: 0.0,
            leaves: self.enters,
            air: Vec::with_capacity(air.len()),
        };
        for [carries, comes] in air {
            // Nothing blows: nothing leaves.
            let takes = match *carries > 0.0 {
                true => carries * (1.0 - (-own / carries).exp()),
                false => 0.0,
            };
            let heat = self.liquid * (1.0 - (-takes / self.liquid).exp()) * (liquid - comes);
            liquid -= heat / self.liquid;
            out.heat += heat;
            out.air.push(match *carries > 0.0 {
                true => comes + heat / carries,
                false => liquid,
            });
        }
        out.leaves = liquid;
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::near;

    const WATER: Core = Core {
        passes: 60.0,
        liquid: 0.05 * 4186.0,
        enters: 60.0,
    };

    fn blown(flows: &[f64]) -> CoreHeat {
        let air: Vec<[f64; 2]> = flows.iter().map(|m| [m * 1007.0, 20.0]).collect();
        WATER.heat(&air)
    }

    #[test]
    fn even_air_is_the_formula() {
        let air = 0.2 * 1007.0;
        let takes = air * (1.0 - f64::exp(-60.0 / air));
        let whole = WATER.liquid * (1.0 - (-takes / WATER.liquid).exp()) * 40.0;
        for flows in [&[0.2][..], &[0.05; 4]] {
            let found = blown(flows);
            near(found.heat, 1838.2441, 1e-7);
            near(found.heat, whole, 1e-12);
            near(found.leaves, 51.2172, 1e-6);
        }
    }

    #[test]
    fn uneven_air_takes_less() {
        for flows in [[0.08, 0.06, 0.04, 0.02], [0.02, 0.04, 0.06, 0.08]] {
            near(blown(&flows).heat, 1781.2478, 1e-7);
        }
        assert_eq!(blown(&[0.0; 4]).heat, 0.0);
    }
}
