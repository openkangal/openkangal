// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bodies in open room that a plane wave meets: what they send back, what
//! they take in, and the field on them.

use super::antenna::{AntennaRoom, Side};
use super::mesh::{in_a_wave, Fine, WaveSpace};
use super::picture::{Drawing, WavePicture, WaveSkin};
use super::tissue::{tissue, Tissue};
use super::{wave_error, WaveCase};
use crate::{AnalysisError, Stage, Watch};
use kangal_waves::far::{cut, directions, pattern};
use kangal_waves::{c64, wave_number, Incoming, Medium, WaveOptions, Waves, C3, J, LIGHT, Z0};
use std::f64::consts::{FRAC_1_SQRT_2, TAU};

/// Elements between the bodies and the layer waves die out in.
const BETWEEN: f64 = 3.0;
/// Steps from pole to pole for the power sent back, and around in the plane
/// of the wave.
const ROWS: usize = 60;
const AROUND: usize = 360;

/// How the electric field of the wave stands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Polarised {
    /// Along one line, this far, rad, from the direction in which the angle
    /// from Z grows towards that in which the angle from X does.
    Straight(f64),
    /// It turns, seen the way the wave goes.
    Right,
    Left,
}

/// A plane wave.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WaveFrom {
    /// Where it comes from: rad from Z, and from X towards Y.
    pub theta: f64,
    pub phi: f64,
    pub field: Polarised,
    /// W/mm².
    pub density: f64,
}

impl WaveFrom {
    fn incoming(&self) -> Incoming {
        let [from, first, second] = directions(self.theta, self.phi);
        let towards = from.map(|v| -v);
        let strength = (2.0 * Z0 * self.density).sqrt();
        // `first`, `second` and the way back stand like X, Y and Z, so seen
        // the way the wave goes `second` is a left turn from `first`.
        let (a, b) = match self.field {
            Polarised::Straight(tilt) => (c64::new(tilt.cos(), 0.0), c64::new(tilt.sin(), 0.0)),
            Polarised::Right => (c64::new(FRAC_1_SQRT_2, 0.0), J * FRAC_1_SQRT_2),
            Polarised::Left => (c64::new(FRAC_1_SQRT_2, 0.0), J * -FRAC_1_SQRT_2),
        };
        let field: C3 = [0, 1, 2].map(|k| (a * first[k] + b * second[k]) * strength);
        Incoming { towards, field }
    }
}

/// What is wanted.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BodyAsked {
    /// Hz.
    pub from: f64,
    pub to: f64,
    /// So many frequencies, both ends among them; each is solved.
    pub points: usize,
    pub wave: WaveFrom,
    /// The moment of the pictures, rad.
    pub phase: f64,
    /// From the bodies to the layer in which waves die out, in the longest
    /// wave lengths.
    pub distance: f64,
    /// kg: also what bodies take in by mass, as a mean over cubes of this.
    pub tissue: Option<f64>,
}

/// The answer at one frequency; areas in mm²: a power over what the wave
/// brings to a square millimetre.
#[derive(Clone, Debug)]
pub struct MetBody {
    /// Hz.
    pub frequency: f64,
    /// Of a body that would send evenly everywhere what this one sends back
    /// to where the wave comes from.
    pub echo: f64,
    /// All that is sent anywhere.
    pub sent_back: f64,
    pub taken_in: f64,
    /// Both, read off straight behind the bodies: a check.
    pub taken_out: f64,
    /// As `echo` into each direction of the plane through Z and the wave, by
    /// the angle from Z, rad.
    pub around: Vec<[f64; 2]>,
    pub tissue: Option<Tissue>,
    pub picture: WavePicture,
}

#[derive(Clone, Debug, Default)]
pub struct BodyResult {
    pub skin: WaveSkin,
    pub points: Vec<MetBody>,
    pub elements: usize,
    pub unknowns: usize,
    pub notes: Vec<String>,
}

impl BodyAsked {
    fn check(&self, case: &WaveCase) -> Result<(), AnalysisError> {
        let good = |v: f64| v > 0.0 && v.is_finite();
        if !(good(self.from) && good(self.to) && self.from <= self.to && self.points > 0) {
            return Err(AnalysisError::BadInput("the range of frequencies"));
        }
        if !good(self.wave.density) {
            return Err(AnalysisError::BadInput("the power of the wave"));
        }
        if !case.ports.is_empty() || case.around != Medium::EMPTY {
            let why = "a wave from outside comes through empty space, and there can be no ports";
            return Err(AnalysisError::Condition(why.into()));
        }
        Ok(())
    }

    fn frequencies(&self) -> Vec<f64> {
        if self.points < 2 || self.from == self.to {
            return vec![self.from];
        }
        let step = (self.to - self.from) / (self.points - 1) as f64;
        let all = (0..self.points).map(|i| self.from + step * i as f64);
        all.collect()
    }
}

/// What the bodies of `case` do to a plane wave.
pub fn compute_wave_body(
    case: &WaveCase,
    asked: &BodyAsked,
    watch: &mut Watch,
) -> Result<BodyResult, AnalysisError> {
    asked.check(case)?;
    let [short, long] = [LIGHT / asked.to, LIGHT / asked.from];
    let room = AntennaRoom {
        distance: asked.distance,
        low: [Side::Open; 3],
    };
    let laid = room.around(case, long)?;
    if !(watch.stage)(Stage::Mesh) {
        return Err(AnalysisError::Stopped);
    }
    // Small enough for the wave, and for some of them before the layer.
    let gap = asked.distance * long / BETWEEN * in_a_wave(case.second_order);
    let fine = Fine {
        length: Some(short.min(gap)),
        ..Fine::default()
    };
    let space = WaveSpace::open(case, &laid.room, fine, watch)?;
    let mut model = space.model(case);
    laid.close(&space, &mut model);
    if !(watch.stage)(Stage::Solve) {
        return Err(AnalysisError::Stopped);
    }
    let stopped = watch.stopped;
    let options = WaveOptions {
        second_order: case.second_order,
        stopped: &stopped,
        ..WaveOptions::default()
    };
    let mut waves = Waves::new(&model, options).map_err(wave_error)?;
    let drawing = Drawing::new(&space, case);
    let wave = asked.wave.incoming();
    let density = wave.density();
    let mut points = Vec::new();
    for frequency in asked.frequencies() {
        if stopped() {
            return Err(AnalysisError::Stopped);
        }
        let k = wave_number(frequency);
        let met = waves.met(k, &wave).map_err(wave_error)?;
        let far = (waves.far_field(&met.sent_back, k, &[])).map_err(wave_error)?;
        let losses = waves.losses(&met.whole, k);
        let area = |per_angle: f64| 2.0 * TAU * per_angle / density;
        let around = cut(&far, asked.wave.phi, AROUND).into_iter();
        points.push(MetBody {
            frequency,
            echo: area(far.intensity(wave.towards.map(|v| -v))),
            sent_back: pattern(&far, ROWS).power / density,
            taken_in: losses.total() / density,
            taken_out: wave.taken_out(k, far.at(wave.towards)) / density,
            tissue: (asked.tissue)
                .map(|mass| tissue(&space, case, &losses, mass))
                .transpose()?,
            around: around.map(|[angle, u]| [angle, area(u)]).collect(),
            picture: drawing.picture(&waves, &met.whole, k, asked.phase, &losses),
        });
    }
    let mut notes = space.notes.clone();
    notes.extend(space.note_if_coarse(case, wave_number(asked.to)));
    Ok(BodyResult {
        elements: waves.elements(),
        unknowns: waves.unknowns(),
        skin: drawing.skin(),
        points,
        notes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wave_goes_away_from_where_it_comes_from() {
        let mut from = WaveFrom {
            theta: 0.0,
            phi: 0.0,
            field: Polarised::Straight(0.0),
            density: 1.0 / (2.0 * Z0),
        };
        let wave = from.incoming();
        assert_eq!(wave.towards.map(|v| v + 0.0), [0.0, 0.0, -1.0]);
        assert!((wave.field[0].re - 1.0).abs() < 1e-12);
        assert!((wave.density() - from.density).abs() < 1e-15);
        // Down, first along X. Seen from above a right turn, as seen the way
        // it goes, is one with the clock: a quarter of a period later the
        // field stands along -Y, and `Re(j e^(jπ/2)) = -1`.
        from.field = Polarised::Right;
        let turning = from.incoming().field;
        let later = turning.map(|e| (e * J).re);
        assert!(later[0].abs() < 1e-12 && later[1] < -0.7, "{later:?}");
        assert!((from.incoming().density() - from.density).abs() < 1e-15);
    }
}
