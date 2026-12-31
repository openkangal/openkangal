// SPDX-License-Identifier: AGPL-3.0-or-later
//! What meets a body as numbers, tables, charts and pictures.

use super::super::levels::Levels;
use super::super::{largest, outside, PASCAL};
use crate::analysis::{
    FieldValues, FormCell, FormValues, Line, Values, Weight, SOUND_LEVEL, SOUND_ON_BODY, SOUND_SIZE,
};
use crate::analysis_fields::{Fields, Skin as Drawn, Step};
use crate::engines::{Computed, Parts};
use glam::DVec3;
use kangal_sound::radiation::{Skin, Surface};
use std::sync::Arc;

/// At one frequency; sizes of pressures in MPa.
pub(super) struct Met {
    pub(super) frequency: f64,
    /// On each piece of the skin.
    pub(super) on_skin: Vec<f64>,
    /// At each microphone.
    pub(super) heard: Vec<f64>,
}

pub(super) struct Found<'a> {
    pub(super) levels: Levels,
    /// The pressure of the wave without the part.
    pub(super) alone: f64,
    /// Up to which frequencies the skin is good and rough, Hz.
    pub(super) carries: [f64; 2],
    pub(super) surface: &'a Surface,
    pub(super) skin: &'a Skin,
    pub(super) microphones: Vec<String>,
    pub(super) all: Vec<Met>,
}

impl Found<'_> {
    /// For every node the pieces around it.
    fn around(&self) -> Vec<Vec<u32>> {
        let mut around = vec![Vec::new(); self.surface.points.len()];
        for (t, piece) in self.surface.triangles.iter().zip(&self.skin.of_triangle) {
            if let Some(p) = piece {
                t.iter().for_each(|n| around[*n as usize].push(*p));
            }
        }
        around
    }

    /// The mean over some pieces by their areas.
    fn mean(&self, values: &[f64], pieces: impl Iterator<Item = usize>) -> f64 {
        let (mut sum, mut area) = (0.0, 0.0);
        for p in pieces {
            sum += values[p] * self.skin.pieces[p].area;
            area += self.skin.pieces[p].area;
        }
        if area > 0.0 {
            sum / area
        } else {
            0.0
        }
    }

    fn step(&self, m: &Met, around: &[Vec<u32>]) -> Step {
        let at = |p: &Vec<u32>| self.mean(&m.on_skin, p.iter().map(|p| *p as usize));
        let sizes: Vec<f64> = around.iter().map(at).collect();
        let level = |p: &f64| self.levels.of(*p, m.frequency);
        Step {
            at: m.frequency,
            forms: vec![
                FieldValues::plain(&SOUND_LEVEL, sizes.iter().map(level).collect()),
                FieldValues::plain(&SOUND_SIZE, sizes.iter().map(|p| p / PASCAL).collect()),
            ],
            ..Step::default()
        }
    }

    /// Highest and mean level on the skin at `m`, and the highest over that of
    /// the wave alone, dB.
    fn on_skin(&self, m: &Met) -> [f64; 3] {
        let most = m.on_skin.iter().copied().fold(0.0, kangal_field::larger);
        let squares: Vec<f64> = m.on_skin.iter().map(|p| p * p).collect();
        let mean = self.mean(&squares, 0..squares.len()).sqrt();
        let level = |p: f64| self.levels.of(p, m.frequency);
        [level(most), level(mean), level(most) - level(self.alone)]
    }

    fn heard(&self, out: FormValues) -> FormValues {
        if self.microphones.is_empty() {
            return out;
        }
        let line = |(i, name): (usize, &String)| -> Line {
            let of = |m: &Met| [m.frequency, self.levels.of(m.heard[i], m.frequency)];
            (name.clone(), self.all.iter().map(of).collect())
        };
        let lines: Vec<Line> = self.microphones.iter().enumerate().map(line).collect();
        let row = |(name, points): &Line| {
            let own: Vec<f64> = points.iter().map(|p| p[1]).collect();
            let most = points[largest(&own)];
            vec![
                FormCell::from(name.clone()),
                FormCell::from(most[1]),
                FormCell::from(most[0]),
            ]
        };
        out.table("microphones", lines.iter().map(row).collect())
            .chart("microphones", lines)
    }

    pub(super) fn computed(self) -> Computed {
        let told: Vec<[f64; 3]> = self.all.iter().map(|m| self.on_skin(m)).collect();
        let gains: Vec<f64> = told.iter().map(|t| t[2]).collect();
        let most = largest(&gains);
        let at = |i: usize| self.all[i].frequency;
        let row = |(m, t): (&Met, &[f64; 3])| {
            let cells = [m.frequency, t[0], t[1], t[2]];
            cells.map(FormCell::from).to_vec()
        };
        let line = |name: &str, of: &dyn Fn(usize) -> f64| -> Line {
            let points = (0..told.len()).map(|i| [at(i), of(i)]).collect();
            (name.to_owned(), points)
        };
        // At 1 kHz, where the ear changes nothing.
        let alone = self.levels.of(self.alone, 1000.0);
        let mut out = FormValues::of(&SOUND_ON_BODY)
            .number("most_gain", gains[most])
            .number("most_gain_at", at(most))
            .number("alone", alone)
            .table("pictures", self.all.iter().zip(&told).map(row).collect())
            .chart(
                "levels",
                vec![
                    line("highest on the skin", &|i| told[i][0]),
                    line("mean on the skin", &|i| told[i][1]),
                    line("the wave alone", &|i| self.levels.of(self.alone, at(i))),
                ],
            )
            .first_shown(most);
        out = self.heard(out);
        let highest = self.all.last().map_or(0.0, |m| m.frequency);
        out = outside::say(out, self.carries, highest);
        let text = "The part is hard and stands still in the open. How it swings under this sound \
                    is another question.";
        out = out.say(Weight::Note, text);
        if self.levels.weighted {
            let text = "All levels are weighted as the ear hears them, dB(A).";
            out = out.say(Weight::Note, text);
        }
        let around = self.around();
        Computed {
            values: Values::Form(out),
            fields: Fields {
                skin: Arc::new(Drawn {
                    nodes: self
                        .surface
                        .points
                        .iter()
                        .map(|p| DVec3::from(*p))
                        .collect(),
                    triangles: self.surface.triangles.clone(),
                    parabolic: false,
                    faces: Vec::new(),
                }),
                steps: self.all.iter().map(|m| self.step(m, &around)).collect(),
            },
            elements: 0,
            meshes: Vec::new(),
            parts: Parts::default(),
        }
    }
}
