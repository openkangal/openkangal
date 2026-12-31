// SPDX-License-Identifier: AGPL-3.0-or-later
//! Concrete, stone and other brittle stuff: pulled, it loses its stiffness
//! over the energy a crack takes; pressed, it goes by friction, and a crack
//! closes. Design: `docs/design/special-laws.md`, "Cracks".

use crate::friction::{Friction, NUMBERS as PLASTIC};
use crate::pulls::split;
use crate::six::{elastic, inverse, symmetric, times, work, Six};
use crate::{positive, Moduli};
use kangal_fe::nonlinear::point::{
    slope_by_differences, About, Number, PointAnswer, PointFault, PointLaw, PointStep,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cracking {
    pub moduli: Moduli,
    /// The strength pulled, MPa.
    pub pull: f64,
    /// The energy a crack takes by its area, N/mm.
    pub energy: f64,
    /// What it does pressed; `None`: it only strains.
    pub pressed: Option<Friction>,
}

const PRESSED: usize = PLASTIC.len();
const GATHERED: usize = PRESSED - 1;
const NUMBERS: [Number; PRESSED + 2] = {
    let mut all = [Number {
        name: "largest pulled strain",
        unit: "",
    }; PRESSED + 2];
    let mut k = 0;
    while k < PRESSED {
        all[k] = PLASTIC[k];
        k += 1;
    }
    all[PRESSED + 1] = Number {
        name: "share of the stiffness lost",
        unit: "",
    };
    all
};
const LARGEST: usize = PRESSED;
/// In what it keeps, the share of the stiffness lost.
const LOST: usize = PRESSED + 1;

/// The longest element that can hold the energy of its crack, mm.
pub fn longest_element(young: f64, pull: f64, energy: f64) -> f64 {
    2.0 * young * energy / (pull * pull)
}

impl Cracking {
    fn young(&self) -> f64 {
        let Moduli { shear, bulk } = self.moduli;
        9.0 * bulk * shear / (3.0 * bulk + shear)
    }

    /// The share lost when the largest strain was `most` in an element of
    /// this size.
    fn share(&self, most: f64, size: f64) -> Result<f64, PointFault> {
        let first = self.pull / self.young();
        if most <= first {
            return Ok(0.0);
        }
        if !(size > 0.0) {
            return Err(PointFault::Failed(
                "a law with cracks needs the size of the element",
            ));
        }
        let falls = self.energy / (self.pull * size) - 0.5 * first;
        if !(falls > 0.0) {
            return Err(PointFault::Failed(
                "an element is longer than the energy of a crack allows: take smaller ones where it cracks",
            ));
        }
        Ok(1.0 - first / most * (-(most - first) / falls).exp())
    }
}

impl PointLaw for Cracking {
    fn about(&self) -> About {
        About {
            numbers: &NUMBERS,
            shear: self.moduli.shear,
            bulk: self.moduli.bulk,
            shares_volume: false,
            needs_time: false,
            symmetric: true,
            stiffens: false,
            lets_go: None,
        }
    }

    fn fault(&self) -> Option<&'static str> {
        if !positive(&[self.pull, self.energy]) {
            return Some("the strength in pull or the energy of a crack is not above zero");
        }
        self.pressed.as_ref().and_then(PointLaw::fault)
    }

    fn answer(
        &self,
        step: &PointStep,
        kept: &[f64],
        keeps: &mut [f64],
    ) -> Result<PointAnswer, PointFault> {
        let whole = elastic(self.moduli.shear, self.moduli.bulk);
        let own: Six = std::array::from_fn(|k| step.strain[k] - kept[k]);
        // What the stuff between the cracks would bear.
        let sound = split(&times(&whole, &own));
        let most = kept[LARGEST].max(sound.sorted()[0] / self.young());
        let share = self.share(most, step.size)?;
        (keeps[LARGEST], keeps[LOST]) = (most, share);
        let part = |s: f64| if s > 0.0 { (1.0 - share) * s } else { s };
        let mut stress = sound.join(sound.sizes.map(part));
        let pulled = sound.join(sound.sizes.map(|s| s.max(0.0)));
        // The energy of the pulled stresses goes with the stiffness.
        let mut lost = (share - kept[LOST]) * 0.5 * work(&pulled, &own);
        let mut flowed = 0.0;
        if let Some(law) = &self.pressed {
            // Friction goes by the stress that is left: the strain that a
            // body without cracks would have under it.
            let soft = inverse(&whole).ok_or(PointFault::Failed("its moduli are not usable"))?;
            let quiet = PointStep {
                strain: times(&soft, &stress),
                slope: false,
                ..*step
            };
            let mut from = [0.0; PRESSED];
            from[GATHERED] = kept[GATHERED];
            let mut to = from;
            let slid = law.answer(&quiet, &from, &mut to)?;
            for k in 0..GATHERED {
                keeps[k] = kept[k] + to[k];
            }
            keeps[GATHERED] = to[GATHERED];
            stress = slid.stress;
            lost += slid.lost;
            flowed = slid.flowed;
        }
        let held: Six = std::array::from_fn(|k| step.strain[k] - keeps[k]);
        let slope = match step.slope {
            true => Some(symmetric(&slope_by_differences(self, step, kept)?)),
            false => None,
        };
        Ok(PointAnswer {
            stress,
            slope,
            stored: 0.5 * work(&stress, &held),
            lost,
            flowed,
            crept: 0.0,
        })
    }
}
