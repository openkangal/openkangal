// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the stream past the blades does to the waves of a wheel: damping that
//! differs from wave to wave, and the push of the wakes of the vanes before
//! it (docs/design/blades-in-the-stream.md). The forces are those of
//! [`kangal_response::stream`].

use super::super::shaken::words;
use super::super::{BodyFace, WheelPlan};
use super::blade::{sections, Section};
use crate::{AnalysisError, Meshed};
use kangal_fe::loaded::WheelWave;
use kangal_response::round::{Driven, RoundModel};
use kangal_response::stream::{ringing, wake_harmonic, Moves, Strip};
use kangal_response::Complex;
use std::f64::consts::TAU;

/// Dents in the stream behind the vanes before the wheel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wakes {
    /// How many vanes.
    pub count: usize,
    /// The speed lost in the middle of a dent, a part of that of the stream.
    pub deep: f64,
    /// From the middle to where `exp(-1/2)` of it is left, mm.
    pub wide: f64,
    /// Multiples of their number that are looked at.
    pub harmonics: usize,
}

/// A stream through the wheel that goes with its turning.
#[derive(Clone, Debug, PartialEq)]
pub struct BladeStream {
    /// Both sides of the one blade of the sector.
    pub faces: Vec<BodyFace>,
    /// Its speed along the axis, mm/s, below zero against its direction, when
    /// the wheel turns with `full`, rad/s.
    pub along: f64,
    pub full: f64,
    /// Its angle to the axis ahead of the blades, rad, with the turning.
    pub turned: f64,
    /// t/mm³.
    pub density: f64,
    /// The speed of sound, mm/s.
    pub sound: f64,
    /// Pieces of the span.
    pub strips: usize,
    pub wakes: Option<Wakes>,
}

impl BladeStream {
    pub(super) fn check(&self, fastest: f64) -> Result<(), AnalysisError> {
        let sound = [self.full, self.density, self.sound];
        let good = sound.iter().all(|v| v.is_finite() && *v > 0.0)
            && self.along.is_finite()
            && self.along != 0.0
            && self.turned.abs() < 1.5
            && (1..=100).contains(&self.strips)
            && !self.faces.is_empty();
        let wakes = self.wakes.is_none_or(|w| {
            w.count > 0 && w.harmonics > 0 && w.wide > 0.0 && (0.0..=1.0).contains(&w.deep)
        });
        if good && wakes && fastest > 0.0 {
            return Ok(());
        }
        Err(AnalysisError::BadInput("the stream past the blades"))
    }

    /// At 1 rad/s: the speed through the wheel and that along the row, against
    /// the turning, as a blade at `radius` has it, mm/s.
    pub(super) fn at(&self, radius: f64) -> [f64; 2] {
        let through = self.along.abs() / self.full;
        [through, radius - through * self.turned.tan()]
    }
}

/// The damping of the waves of one number and way, measured or from
/// elsewhere.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WaveDamping {
    pub diameters: usize,
    /// 1: those with the turning, -1: against it, 0: both.
    pub runs: i8,
    /// A part of the critical one, in place of that of the plan; below zero
    /// something feeds them.
    pub damping: f64,
}

/// What acts on the waves besides the loads and the even damping.
pub(super) struct Blown<'a> {
    stream: Option<&'a BladeStream>,
    /// Its strips from the hub outwards, none without a stream.
    cut: Vec<Section>,
    by_wave: &'a [WaveDamping],
}

/// The step from a blade to the next against the turning, rad.
fn step(d: Driven, sectors: usize) -> f64 {
    let step = TAU * d.diameters as f64 / sectors as f64;
    if d.back {
        step
    } else {
        -step
    }
}

/// So often a frequency is corrected by the stream, and how well.
const ROUNDS: usize = 8;
const SETTLED: f64 = 1e-3;
/// A motion whose frequency falls below this part of its own under the stream
/// no longer swings: it turns away.
const LEAST: f64 = 0.3;

impl<'a> Blown<'a> {
    pub fn new(
        meshed: &Meshed,
        wheel: &WheelPlan,
        stream: Option<&'a BladeStream>,
        by_wave: &'a [WaveDamping],
    ) -> Result<Blown<'a>, AnalysisError> {
        let cut = stream.map(|s| sections(meshed, wheel, s)).transpose()?;
        Ok(Blown {
            cut: cut.unwrap_or_default(),
            stream,
            by_wave,
        })
    }

    /// Thin plates say nothing of a stream faster than sound.
    pub fn check(&self, fastest: f64) -> Result<(), AnalysisError> {
        let sound = self.stream.map_or(f64::INFINITY, |s| s.sound);
        for (section, strip) in self.strips(fastest) {
            if strip.speed >= sound {
                return Err(AnalysisError::Condition(format!(
                    "at the radius {:.1} mm and {:.0} 1/min the blade has a stream of {:.0} m/s, \
                     faster than sound: its damping cannot be worked out with thin plates",
                    section.radius,
                    60.0 * fastest / TAU,
                    1e-3 * strip.speed
                )));
            }
        }
        Ok(())
    }

    pub fn is_none(&self) -> bool {
        self.stream.is_none() && self.by_wave.is_empty()
    }

    /// The strips at `speed`, rad/s.
    fn strips(&self, speed: f64) -> impl Iterator<Item = (&Section, Strip)> {
        self.cut.iter().map(move |s| {
            let strip = Strip {
                speed: s.strip.speed * speed,
                ..s.strip
            };
            (s, strip)
        })
    }

    /// The part of [`RoundModel::stream`] of the waves `block` of `d` when the
    /// wheel turns with `speed`, rad/s, and whether a strip was left out
    /// because it swings too fast for its stream.
    pub fn on(
        &self,
        model: &RoundModel,
        waves: &[WheelWave],
        d: Driven,
        speed: f64,
    ) -> Result<(Vec<Complex>, bool), AnalysisError> {
        let block = model.block(d);
        let mut out = vec![Complex::ZERO; block.len() * block.len()];
        let mut left_out = false;
        if speed > 0.0 {
            let moves: Vec<Vec<Moves>> = (self.strips(speed))
                .map(|(s, _)| block.iter().map(|w| s.moved(&waves[*w], d.back)).collect())
                .collect();
            let step = step(d, model.count);
            for (j, wave) in block.iter().enumerate() {
                let (column, beyond) =
                    self.column(&moves, j, model.waves[*wave].omega2, step, speed)?;
                left_out |= beyond;
                for (i, a) in column.into_iter().enumerate() {
                    out[i * block.len() + j] = a;
                }
            }
        }
        let runs = if d.back { 1 } else { -1 };
        let typed = |t: &&WaveDamping| {
            t.diameters == d.diameters && (t.runs == 0 || t.runs == runs || !runs_free(d, model))
        };
        if let Some(t) = self.by_wave.iter().rev().find(typed) {
            for (i, wave) in block.iter().enumerate() {
                let more = 2.0 * (t.damping - model.damping) * model.waves[*wave].omega2;
                out[i * block.len() + i] += Complex::new(0.0, -more);
            }
        }
        Ok((out, left_out))
    }

    /// What motion `j` of the block causes on all of them, worked out at the
    /// frequency it has in the stream.
    fn column(
        &self,
        moves: &[Vec<Moves>],
        j: usize,
        omega2: f64,
        step: f64,
        speed: f64,
    ) -> Result<(Vec<Complex>, bool), AnalysisError> {
        let still = omega2.sqrt();
        let mut omega = still;
        for _ in 0..ROUNDS {
            let count = moves.first().map_or(0, Vec::len);
            let mut out = vec![Complex::ZERO; count];
            let mut left_out = false;
            for ((_, strip), moves) in self.strips(speed).zip(moves) {
                if !strip.holds_at(omega) {
                    left_out = true;
                    continue;
                }
                let pushes = strip.pushes(omega, step).map_err(words)?;
                for (out, own) in out.iter_mut().zip(moves) {
                    *out += strip.between(&pushes, own, &moves[j]);
                }
            }
            let own = out.get(j).map_or(0.0, |a| a.re);
            let next = still * (1.0 - 0.5 * own / omega2);
            if next < LEAST * still {
                return Err(AnalysisError::Condition(format!(
                    "at {:.0} 1/min the stream pushes the blade over: its motion of {:.0} Hz loses \
                     its stiffness (divergence)",
                    60.0 * speed / TAU,
                    still / TAU
                )));
            }
            if (next - omega).abs() <= SETTLED * still {
                return Ok((out, left_out));
            }
            omega = next;
        }
        Err(AnalysisError::Condition(format!(
            "at {:.0} 1/min the stream is too strong for the blade: the frequency of its motion \
             of {:.0} Hz does not settle",
            60.0 * speed / TAU,
            still / TAU
        )))
    }

    /// The forces of the wakes that come `order` times a turn on every wave,
    /// added to `force`; as those of [`super::force::Forces::on_waves`].
    pub fn wakes_on(
        &self,
        order: usize,
        waves: &[WheelWave],
        d: Driven,
        sectors: usize,
        speed: f64,
        force: &mut [Complex],
    ) -> Result<bool, AnalysisError> {
        let Some(stream) = self.stream else {
            return Ok(false);
        };
        let Some(wakes) = stream.wakes else {
            return Ok(false);
        };
        let harmonic = order / wakes.count;
        if order % wakes.count != 0 || harmonic > wakes.harmonics || speed <= 0.0 {
            return Ok(false);
        }
        let mut left_out = false;
        let omega = order as f64 * speed;
        let ahead = stream.at(0.0)[0] * speed / stream.turned.cos();
        for (section, strip) in self.strips(speed) {
            if !strip.holds_at(omega) {
                left_out = true;
                continue;
            }
            let apart = TAU * section.radius / wakes.count as f64;
            let lost = wake_harmonic(wakes.deep * ahead, wakes.wide, apart, harmonic);
            let gust = lost * (stream.turned + strip.stagger).sin();
            // The dents lie along the stream ahead of the blades.
            let leant = section.down * stream.turned.tan() / section.radius;
            let phase = order as f64 * (section.angle - leant);
            let gust = Complex::turned(phase) * gust;
            let pushes = strip.pushes(omega, step(d, sectors)).map_err(words)?;
            for (f, w) in force.iter_mut().zip(waves) {
                if w.diameters == d.diameters {
                    *f += strip.driven_by(&pushes, &section.moved(w, d.back), gust);
                }
            }
        }
        Ok(left_out)
    }

    /// What is to be known of the stream at `speed`, for a swing of `omega`.
    pub fn told(&self, speed: f64, omega: f64) -> Option<StreamTold> {
        let (stream, cut) = (self.stream?, &self.cut);
        let tip = cut.last()?;
        let quick = self.strips(speed).map(|(_, s)| s.quickness(omega));
        let quick: Vec<f64> = quick.collect();
        let met = cut
            .iter()
            .map(|s| s.met)
            .max_by(|a, b| a.abs().total_cmp(&b.abs()))?;
        let row = tip.stream.map(|v| v * speed);
        Some(StreamTold {
            fastest: tip.strip.speed * speed,
            of_sound: tip.strip.speed * speed / stream.sound,
            met,
            quickness: [quick[0], quick[quick.len() - 1]],
            rings: ringing(omega, tip.strip.distance, row, stream.sound),
        })
    }
}

/// Can the wave run two ways?
fn runs_free(d: Driven, model: &RoundModel) -> bool {
    d.diameters != 0 && 2 * d.diameters != model.count
}

/// How the stream meets the blades.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StreamTold {
    /// At the tip, mm/s, and over the speed of sound.
    pub fastest: f64,
    pub of_sound: f64,
    /// The largest angle between stream and chord, rad; above zero it comes
    /// from further ahead of the turning.
    pub met: f64,
    /// `w b / W` with the half chord `b`, at the hub and at the tip.
    pub quickness: [f64; 2],
    /// The steps from blade to blade, rad, between which the blades send
    /// waves out at the tip.
    pub rings: Option<[f64; 2]>,
}
