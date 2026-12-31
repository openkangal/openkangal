// SPDX-License-Identifier: AGPL-3.0-or-later
//! The noise of a fan by its kind, flow and pressure: the method of the ASHRAE
//! handbooks as printed in UFC 3-450-01, Noise and Vibration Control (US
//! Department of Defense). Design:
//! `docs/design/flow-noise.md`, "Fans".

use super::{positive, Noise, OCTAVES};
use crate::SoundError;
use std::f64::consts::{PI, SQRT_2};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FanKind {
    /// A drum whose blades lean back, plain or like wings.
    Backward,
    /// A drum of many small blades that lean forward.
    Forward,
    /// A wheel of straight blades.
    Radial,
    /// Along the axis, in a pipe with guide vanes.
    VaneAxial,
    /// Along the axis, in a pipe without them.
    TubeAxial,
    /// Along the axis, in a wall or in the open.
    Propeller,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fan {
    pub kind: FanKind,
    /// m³/s.
    pub flow: f64,
    /// The whole pressure it adds, Pa.
    pub pressure: f64,
    /// Over the tips of the blades, m.
    pub diameter: f64,
    /// Of the hub over that of the blades; only [`FanKind::VaneAxial`].
    pub hub: f64,
    pub blades: u32,
    /// Turns in a second.
    pub speed: f64,
    /// Of the best this fan can do, 0 to 1.
    pub efficiency: f64,
    /// Inlet and outlet together, or one of them alone.
    pub both_ends: bool,
}

/// Levels in the octaves from 63 Hz on for 1 cubic foot a minute against 1
/// inch of water, dB, and what the passing blades add in theirs.
type Row = ([f64; 8], f64);

const INCH: f64 = 0.0254;
/// Cubic feet a minute in a m³/s, Pa in an inch of water.
const FEET: f64 = 2118.88;
const WATER: f64 = 249.089;
/// The tables do not say; books on the method name about this much.
const UNCERTAINTY: f64 = 4.0;
const AIR_SPEED: f64 = 343.2;

impl Fan {
    fn row(&self) -> (Row, Option<&'static str>) {
        let large = |inches: f64| self.diameter > inches * INCH;
        let water = self.pressure / WATER;
        let mut doubt = None;
        let row = match self.kind {
            FanKind::Backward if large(30.0) => {
                ([37.0, 37.0, 36.0, 31.0, 27.0, 20.0, 16.0, 14.0], 3.0)
            }
            FanKind::Backward => ([42.0, 42.0, 40.0, 36.0, 31.0, 25.0, 21.0, 16.0], 3.0),
            FanKind::Forward => ([50.0, 50.0, 40.0, 33.0, 33.0, 28.0, 23.0, 18.0], 2.0),
            FanKind::Radial => {
                if !(4.0..=60.0).contains(&water) {
                    doubt = Some("the rule for such a wheel is made for 1 to 15 kPa");
                }
                match (water, large(40.0)) {
                    (..10.0, true) => ([53.0, 44.0, 40.0, 36.0, 34.0, 29.0, 26.0, 23.0], 7.0),
                    (..10.0, false) => ([64.0, 56.0, 50.0, 40.0, 39.0, 36.0, 31.0, 28.0], 7.0),
                    (..20.0, true) => ([55.0, 51.0, 42.0, 39.0, 35.0, 30.0, 26.0, 23.0], 8.0),
                    (..20.0, false) => ([65.0, 60.0, 48.0, 45.0, 43.0, 38.0, 34.0, 31.0], 8.0),
                    (_, true) => ([58.0, 55.0, 50.0, 45.0, 43.0, 41.0, 38.0, 35.0], 8.0),
                    (_, false) => ([68.0, 64.0, 56.0, 51.0, 51.0, 49.0, 46.0, 43.0], 8.0),
                }
            }
            FanKind::VaneAxial => {
                if !(0.3..=0.8).contains(&self.hub) {
                    doubt = Some("the rule is made for hubs of 0.3 to 0.8 of the diameter");
                }
                match self.hub {
                    ..0.4 => ([46.0, 40.0, 40.0, 45.0, 44.0, 42.0, 35.0, 31.0], 6.0),
                    ..0.6 => ([46.0, 40.0, 43.0, 40.0, 38.0, 33.0, 27.0, 25.0], 6.0),
                    _ => ([56.0, 49.0, 48.0, 48.0, 46.0, 44.0, 40.0, 37.0], 6.0),
                }
            }
            FanKind::TubeAxial if large(40.0) => {
                ([48.0, 43.0, 44.0, 46.0, 44.0, 43.0, 36.0, 34.0], 7.0)
            }
            FanKind::TubeAxial => ([45.0, 44.0, 46.0, 50.0, 49.0, 48.0, 40.0, 37.0], 7.0),
            FanKind::Propeller => ([45.0, 48.0, 55.0, 53.0, 52.0, 49.0, 43.0, 39.0], 5.0),
        };
        (row, doubt)
    }

    /// Hz.
    pub fn blade_passing(&self) -> f64 {
        f64::from(self.blades) * self.speed
    }

    pub fn noise(&self) -> Result<Noise, SoundError> {
        positive(&[
            ("the flow of the fan", self.flow),
            ("the pressure of the fan", self.pressure),
            ("the diameter of the fan", self.diameter),
            ("the speed of the fan", self.speed),
            ("the number of its blades", f64::from(self.blades)),
        ])?;
        if !(0.0..=1.0).contains(&self.efficiency) {
            return Err(SoundError::BadValue("the efficiency of the fan".into()));
        }
        let ((row, passing), doubt) = self.row();
        let mut doubts: Vec<String> = doubt.map(str::to_owned).into_iter().collect();
        let away = match self.efficiency {
            0.9.. => 0.0,
            0.85.. => 3.0,
            0.75.. => 6.0,
            0.65.. => 9.0,
            0.55.. => 12.0,
            e => {
                if e < 0.5 {
                    doubts.push("so far from its best point a fan can be louder still".into());
                }
                15.0
            }
        };
        let both = if self.both_ends { 3.0 } else { 0.0 };
        let more = 10.0 * (self.flow * FEET).log10() + 20.0 * (self.pressure / WATER).log10();
        let bands = row.map(|k| k + more + away + both);
        let at = self.blade_passing();
        let own = OCTAVES
            .iter()
            .position(|m| (m / SQRT_2..m * SQRT_2).contains(&at));
        // What the blades add to their octave is a tone.
        let tone = |i: usize| {
            let extra = 10f64.powf(0.1 * passing) - 1.0;
            (at, bands[i] + 10.0 * extra.log10())
        };
        if own.is_none() {
            doubts.push(format!(
                "the tone of the blades at {at:.0} Hz is not in the rule"
            ));
        }
        let tip = PI * self.diameter * self.speed;
        if tip > 0.8 * AIR_SPEED {
            doubts.push(format!(
                "the tips run at {:.2} of the speed of sound, where fans are louder than the rule",
                tip / AIR_SPEED
            ));
        }
        Ok(Noise {
            bands,
            tones: own.map(tone).into_iter().collect(),
            uncertainty: UNCERTAINTY,
            doubts,
        })
    }
}
