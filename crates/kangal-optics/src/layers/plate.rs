// SPDX-License-Identifier: AGPL-3.0-or-later
//! A thick plate with thin layers on its faces. The light in it has lost
//! step: the parts that go to and fro are added as light, not as waves.

use super::{meet, Swing};
use crate::error::OpticsError;
use crate::surface::Film;
use kangal_response::Complex;
use std::f64::consts::TAU;

const NM: f64 = 1e-6;

#[derive(Clone, Debug, PartialEq)]
pub struct Plate {
    /// Of the medium on both sides.
    pub around: f64,
    pub index: f64,
    /// The imaginary part of its index.
    pub loss: f64,
    /// mm.
    pub thick: f64,
    /// On the face the light comes to, the first one met first.
    pub front: Vec<Film>,
    /// On the other face, the one next to the plate first.
    pub rear: Vec<Film>,
}

/// Parts of the light.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Whole {
    pub reflected: f64,
    pub passed: f64,
}

impl Plate {
    /// What light of the length `nm` that swings one way does; `s` is n·sin
    /// of its angle.
    pub fn meet(&self, s: f64, nm: f64, swing: Swing) -> Result<Whole, OpticsError> {
        if s >= self.index || s >= self.around {
            return Err(OpticsError::Value("the angle of the light at the plate"));
        }
        let [around, own] = [self.around, self.index].map(Complex::from);
        let into = meet(&self.front, [around, own], s, nm, swing)?;
        let mut turned = self.front.clone();
        turned.reverse();
        // From within the light meets the layers the other way round.
        let within = meet(&turned, [own, around], s, nm, swing)?;
        let out = meet(&self.rear, [own, around], s, nm, swing)?;
        let cos = (1.0 - (s / self.index).powi(2)).sqrt();
        // Of the light, once through: twice the loss of the field.
        let once = (-2.0 * TAU * self.loss * self.thick / (nm * NM * cos)).exp();
        let round = 1.0 - within.reflected * out.reflected * once * once;
        Ok(Whole {
            reflected: into.reflected
                + into.passed * within.passed * out.reflected * once * once / round,
            passed: into.passed * out.passed * once / round,
        })
    }
}
