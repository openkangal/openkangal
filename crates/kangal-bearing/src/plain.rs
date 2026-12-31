// SPDX-License-Identifier: AGPL-3.0-or-later
//! A plain bearing carried by its oil film (docs/design/bearings.md, "Plain
//! bearings"): the short bearing of Ocvirk, whose film is open at both ends
//! and tears off where it would have to pull. It leaves out the oil that the
//! pressure drives round, so it promises too much the wider the bearing is: 8 %
//! at a quarter of the diameter, 28 % at half of it with the shaft 0.6 off the
//! middle. [`crate::Bush`] has no such limit.

use crate::error::positive;
use crate::support::VISCOUS;
use crate::{Answer, BearingError};
use std::f64::consts::PI;

/// A shaft in a round bush.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plain {
    /// Of the shaft, mm.
    pub diameter: f64,
    pub width: f64,
    /// The room all round the shaft when it stands in the middle, mm.
    pub gap: f64,
    /// Of the oil as warm as it is in the film, mPa·s.
    pub viscosity: f64,
}

/// The shaft afloat.
#[derive(Clone, Debug, PartialEq)]
pub struct PlainState {
    /// How far the shaft is off the middle, over the gap.
    pub reach: f64,
    /// The angle from the load to the narrowest place, in the way the shaft
    /// turns, radians.
    pub behind: f64,
    /// The thinnest film, mm.
    pub thinnest: f64,
    /// `x` along the load, `y` a quarter turn on in the way the shaft turns.
    pub answer: Answer,
    /// The moment that brakes the shaft, N·mm, and the heat it makes, W.
    pub moment: f64,
    pub heat: f64,
    /// The oil that runs out at the ends, mm³/s, and how much warmer than it
    /// came in when it takes all the heat, K.
    pub flow: f64,
    pub warmer: f64,
    /// The largest pressure of the film, MPa.
    pub pressure: f64,
    /// The pressure in the middle of the width over the angle from the load on
    /// in the way the shaft turns, from -pi to pi.
    pub around: Vec<[f64; 2]>,
}

/// The heat oil takes, mJ/(mm³·K): 860 kg/m³ times 2000 J/(kg·K).
pub(crate) const HEAT_OF_OIL: f64 = 1.72;

/// Places at which the pressure is told.
const PLACES: usize = 180;

impl Plain {
    pub fn check(&self) -> Result<(), BearingError> {
        positive(self.diameter, "the diameter of the shaft")?;
        positive(self.width, "the width of the bearing")?;
        positive(self.gap, "the gap around the shaft")?;
        positive(self.viscosity, "the viscosity of the oil")
    }

    /// Carrying `load` N across the axis at `speed` rad/s, both above 0.
    pub fn at(&self, load: f64, speed: f64) -> Result<PlainState, BearingError> {
        self.check()?;
        positive(load, "the load of a plain bearing")?;
        positive(speed, "the speed of a plain bearing")?;
        let radius = 0.5 * self.diameter;
        let oil = VISCOUS * self.viscosity;
        // Force over the speed of the shaft.
        let scale = oil * radius * self.width.powi(3) / (self.gap * self.gap);
        let carried = |e: f64| {
            let [inward, along] = film(e);
            scale * speed * inward.hypot(along)
        };
        // It carries the more the nearer the shaft comes to the bush.
        let (mut low, mut high) = (0.0, 1.0);
        for _ in 0..200 {
            let e = 0.5 * (low + high);
            if carried(e) < load {
                low = e;
            } else {
                high = e;
            }
        }
        let e = 0.5 * (low + high);
        let [inward, along] = film(e);
        let open = 1.0 - e * e;
        // The shaft lies on the bush: no film is left that could carry.
        if !(open > 0.0) {
            return Err(BearingError::NoBalance);
        }
        let shear = 2.0 * PI * oil * speed * radius.powi(3) * self.width / self.gap;
        let moment = shear / open.sqrt() + 0.5 * self.gap * e * scale * speed * along;
        // mW.
        let heat = moment * speed;
        let flow = speed * radius * self.width * self.gap * e;
        let behind = along.atan2(inward);
        // Seen from the narrowest place; the film is torn behind it.
        let most = 0.75 * oil * speed * self.width.powi(2) / (self.gap * self.gap);
        let at = |a: f64| (-most * e * a.sin() / (1.0 + e * a.cos()).powi(3)).max(0.0);
        let around: Vec<[f64; 2]> = (0..PLACES)
            .map(|i| 2.0 * PI * i as f64 / PLACES as f64 - PI)
            .map(|a| [a, at(a - behind)])
            .collect();
        Ok(PlainState {
            reach: e,
            behind,
            thinnest: self.gap * (1.0 - e),
            answer: self.answer(e, scale, speed),
            moment,
            heat: 1e-3 * heat,
            flow,
            warmer: heat / (flow * HEAT_OF_OIL),
            pressure: around.iter().map(|p| p[1]).fold(0.0, kangal_field::larger),
            around,
        })
    }

    /// The answer to small motions about the place off the middle by `e`.
    ///
    /// A shaft that goes around in the bush with `p` and outward with `v`
    /// is pushed by the film as one that turns with `speed - 2 p`, and
    /// `v` is braked beside that.
    fn answer(&self, e: f64, scale: f64, speed: f64) -> Answer {
        let open = 1.0 - e * e;
        let [inward, along] = film(e);
        let of_inward = 2.0 * e * (1.0 + e * e) / open.powi(3);
        let of_along = 0.25 * PI * (1.0 + 2.0 * e * e) / open.powf(2.5);
        let outward = 0.5 * PI * (1.0 + 2.0 * e * e) / open.powf(2.5);
        let across = 2.0 * e / (open * open);
        // Against a motion outward and one along the way it turns, forces
        // outward and along (rows).
        let force = scale * speed / self.gap;
        let stiffness = [
            [force * of_inward, force * along / e],
            [-force * of_along, force * inward / e],
        ];
        let slow = scale / self.gap;
        let damping = [
            [slow * outward, -slow * across],
            [-slow * across, slow * 0.5 * PI / open.powf(1.5)],
        ];
        // The load points `behind` against the turning from the outward way.
        let (sin, cos) = along.atan2(inward).sin_cos();
        Answer {
            stiffness: turned(stiffness, cos, sin),
            damping: turned(damping, cos, sin),
        }
    }
}

/// The push of the film towards the middle and along the way the shaft
/// turns, without its scale, when it stands off the middle by `e`.
fn film(e: f64) -> [f64; 2] {
    let open = 1.0 - e * e;
    [e * e / (open * open), 0.25 * PI * e / open.powf(1.5)]
}

/// `m`, given along the way outward and across it, along the load and
/// across it: outward stands at the angle of (`cos`, `sin`) from the load.
pub(crate) fn turned(m: [[f64; 2]; 2], cos: f64, sin: f64) -> [[f64; 2]; 2] {
    let q = [[cos, -sin], [sin, cos]];
    std::array::from_fn(|i| {
        std::array::from_fn(|j| {
            let mut sum = 0.0;
            for (k, row) in m.iter().enumerate() {
                for (l, v) in row.iter().enumerate() {
                    sum += q[i][k] * v * q[j][l];
                }
            }
            sum
        })
    })
}

#[cfg(test)]
#[path = "plain_tests.rs"]
mod tests;
