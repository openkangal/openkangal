// SPDX-License-Identifier: AGPL-3.0-or-later
//! The sound of a room as numbers, tables, charts and pictures.

use super::super::levels::{telling, Levels};
use super::super::narrow;
use super::super::words::say_fineness;
use super::super::{largest, PASCAL, WATT};
use crate::analysis::{
    FieldValues, FormCell, FormValues, Line, Values, Weight, ROOM_SOUND, SOUND_LEVEL, SOUND_MOMENT,
    SOUND_SIZE,
};
use crate::analysis_fields::{Fields, Skin, Step};
use crate::engines::{Computed, Parts};
use kangal_analysis::structure::skin_of;
use kangal_analysis::Meshed;
use kangal_sound::filling::Filling;
use kangal_sound::silencer::Transmission;
use kangal_sound::{c64, Fineness, Medium, Sound};
use std::sync::Arc;

/// More than this part left of the equations is reported.
const GOOD: f64 = 1e-6;

pub(super) struct Found {
    pub(super) in_air: bool,
    /// Levels as the ear hears them?
    pub(super) weighted: bool,
    pub(super) pictures: usize,
    pub(super) fineness: Fineness,
    pub(super) volume: f64,
    pub(super) medium: Medium,
    pub(super) sound: Sound,
    /// Of a silencer.
    pub(super) passed: Option<Transmission>,
    /// All pressures of `sound` are times this, MPa.
    pub(super) scale: c64,
    /// Of the borders of the room.
    pub(super) names: Vec<String>,
    /// The microphones: name and weights of the nodes.
    pub(super) heard: Vec<(String, Vec<(u32, f64)>)>,
    /// What the air swings in everywhere, when not freely.
    pub(super) filling: Option<Filling>,
    /// Absorbers whose laws do not hold at all of the frequencies.
    pub(super) doubted: Vec<String>,
}

impl Found {
    fn frequencies(&self) -> &[f64] {
        &self.sound.frequencies
    }

    /// The level of a pressure of this size (MPa) at a frequency.
    fn level(&self, size: f64, frequency: f64) -> f64 {
        let levels = Levels {
            in_air: self.in_air,
            weighted: self.weighted,
        };
        levels.of(size, frequency)
    }

    /// `sizes`, one for each frequency, as levels.
    fn levels(&self, sizes: impl Iterator<Item = f64>) -> Vec<f64> {
        let each = sizes.zip(self.frequencies());
        each.map(|(p, f)| self.level(p, *f)).collect()
    }

    fn line(&self, name: &str, values: &[f64]) -> Line {
        let points = self.frequencies().iter().zip(values);
        (name.to_owned(), points.map(|(f, v)| [*f, *v]).collect())
    }

    fn mean(&self) -> Vec<f64> {
        let scale = self.scale.norm();
        let sizes = self.sound.mean_square();
        self.levels(sizes.into_iter().map(|s| scale * s.sqrt()))
    }

    fn microphones(&self) -> Vec<(&str, Vec<f64>)> {
        let scale = self.scale.norm();
        let sizes = |weights: &[(u32, f64)]| {
            let all = self.sound.read(weights).into_iter();
            self.levels(all.map(|p| scale * p.norm()))
        };
        let of = |own: &(String, Vec<(u32, f64)>)| sizes(&own.1);
        let names = self.heard.iter().map(|h| h.0.as_str());
        names.zip(self.heard.iter().map(of)).collect()
    }

    /// Where the sound goes: for each border its part of all that is taken,
    /// over all frequencies together, and the most it takes.
    fn ends(&self) -> Vec<Vec<FormCell>> {
        let by = WATT * self.scale.norm_sqr();
        let count = self.names.len();
        let all: Vec<Vec<f64>> = (0..count).map(|i| self.sound.taken(i)).collect();
        let whole: f64 = all.iter().flatten().sum();
        let row = |(name, own): (&String, &Vec<f64>)| {
            let most = largest(own);
            vec![
                FormCell::from(name.clone()),
                FormCell::from(if whole > 0.0 {
                    100.0 * own.iter().sum::<f64>() / whole
                } else {
                    0.0
                }),
                FormCell::from(by * own[most]),
                FormCell::from(self.frequencies()[most]),
            ]
        };
        self.names.iter().zip(&all).map(row).collect()
    }

    /// The picture at frequency number `i`, and its highest level.
    fn step(&self, i: usize) -> (Step, f64) {
        let at = self.frequencies()[i];
        let all = self.sound.pressure(i);
        let all: Vec<c64> = all.into_iter().map(|p| p * self.scale).collect();
        let sizes: Vec<f64> = all.iter().map(|p| p.norm()).collect();
        let levels: Vec<f64> = sizes.iter().map(|p| self.level(*p, at)).collect();
        let highest = levels.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let pascals = |v: f64| v / PASCAL;
        let moment = all.iter().map(|p| pascals(p.re)).collect();
        let forms = vec![
            FieldValues::plain(&SOUND_LEVEL, levels),
            FieldValues::plain(&SOUND_SIZE, sizes.into_iter().map(pascals).collect()),
            FieldValues::plain(&SOUND_MOMENT, moment),
        ];
        let step = Step {
            at,
            forms,
            ..Step::default()
        };
        (step, highest)
    }

    pub(super) fn computed(self, meshed: Meshed) -> Computed {
        let mean = self.mean();
        let microphones = self.microphones();
        let shown = telling(&mean, self.pictures);
        let made: Vec<(Step, f64)> = shown.iter().map(|i| self.step(*i)).collect();
        let picture = |(i, (step, highest)): (&usize, &(Step, f64))| {
            vec![
                FormCell::from(step.at),
                FormCell::from(mean[*i]),
                FormCell::from(*highest),
            ]
        };
        let pictures: Vec<Vec<FormCell>> = shown.iter().zip(&made).map(picture).collect();
        let loudest = largest(&mean);
        let first = shown.iter().position(|i| *i == loudest).unwrap_or(0);
        let mut lines = vec![self.line("mean of the space", &mean)];
        lines.extend(microphones.iter().map(|(name, l)| self.line(name, l)));
        let microphone = |(name, levels): &(&str, Vec<f64>)| {
            let most = largest(levels);
            vec![
                FormCell::from((*name).to_owned()),
                FormCell::from(levels[most]),
                FormCell::from(self.frequencies()[most]),
            ]
        };
        let highest = self.frequencies().last().copied().unwrap_or(0.0);
        let mut out = FormValues::of(&ROOM_SOUND)
            .number("loudest", mean[loudest])
            .number("loudest_at", self.frequencies()[loudest])
            .number("volume", self.volume)
            .number("speed", self.medium.speed)
            .table("pictures", pictures)
            .chart("levels", lines)
            .first_shown(first);
        if !microphones.is_empty() {
            let rows = microphones.iter().map(microphone).collect();
            out = out.table("microphones", rows);
        }
        if !self.names.is_empty() {
            out = out.table("ends", self.ends());
        }
        out = say_fineness(out, &self.fineness, self.medium.speed, highest);
        out = self.silencer(out, highest);
        if let Some(filling) = &self.filling {
            let lowest = self.frequencies().first().copied().unwrap_or(highest);
            out = narrow::say(out, filling, [lowest, highest]);
        }
        if !self.doubted.is_empty() {
            let text = format!(
                "At some of these frequencies the law of {} does not hold: a layer by its flow \
                 resistivity is trusted from a hundredth of that number to all of it in Hz, a \
                 sheet with holes while a wave is longer than ten holes.",
                self.doubted.join(", ")
            );
            out = out.say(Weight::Warning, text);
        }
        if self.weighted {
            let text = "All levels are weighted as the ear hears them, dB(A).";
            out = out.say(Weight::Note, text);
        }
        let left = self.sound.remainder();
        if !(left <= GOOD) {
            let text = format!("The equations are met only to {left:.1e}: do not trust them.");
            out = out.say(Weight::Warning, text);
        }
        let drawn = skin_of(&[&meshed]);
        Computed {
            values: Values::Form(out),
            fields: Fields {
                skin: Arc::new(Skin {
                    nodes: drawn.nodes,
                    triangles: drawn.triangles,
                    parabolic: true,
                    faces: Vec::new(),
                }),
                steps: made.into_iter().map(|m| m.0).collect(),
            },
            elements: meshed.elements(),
            meshes: vec![meshed],
            parts: Parts {
                notes: vec!["the space of the sound is shown, not the part".into()],
                ..Parts::default()
            },
        }
    }

    fn silencer(&self, out: FormValues, highest: f64) -> FormValues {
        let Some(t) = &self.passed else { return out };
        let down: Vec<f64> = t.loss.iter().map(|l| -l).collect();
        let least = largest(&down);
        let mut out = out
            .number("least_loss", t.loss[least])
            .number("least_loss_at", self.frequencies()[least])
            .chart("loss", vec![self.line("transmission loss", &t.loss)]);
        if t.plane_up_to < highest {
            let text = format!(
                "Above {:.0} Hz waves can run across the pipes at the two ends; the transmission \
                 loss holds only below.",
                t.plane_up_to
            );
            out = out.say(Weight::Warning, text);
        }
        out
    }
}
