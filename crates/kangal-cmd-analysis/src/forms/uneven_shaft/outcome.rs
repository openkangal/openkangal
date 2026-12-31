// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where the shaft swings up and how its weight shakes it, as the numbers,
//! tables and curves of the study.

use crate::analysis::{FormCell, FormValues, ItemId, Values, Weight, UNEVEN_SHAFT};
use crate::analysis_fields::{Fields, Skin};
use crate::analysis_structure::solved_bodies;
use crate::engines::rotor::per_minute;
use crate::engines::{on_faces, Computed, Job, Parts};
use kangal_analysis::structure::skin_of;
use kangal_analysis::Meshed;
use kangal_rotor::{Band, Sagging};
use std::sync::Arc;

/// A band nearer to the running speed than this part of it is told of.
const CLOSE: f64 = 0.1;

pub(super) struct Found<'a> {
    /// rad/s.
    pub(super) running: f64,
    /// 1/s.
    pub(super) running_growth: f64,
    /// None without a pull across it, or right on a critical speed.
    pub(super) running_sag: Option<Sagging>,
    /// kg.
    pub(super) mass: f64,
    /// The most a piece of the shaft is from round.
    pub(super) off_round: f64,
    pub(super) bands: Vec<Band>,
    /// The speed (rad/s) and the growth (1/s).
    pub(super) growth: Vec<[f64; 2]>,
    pub(super) under_weight: Vec<Sagging>,
    pub(super) notes: Vec<String>,
    pub(super) bodies: &'a [ItemId],
}

impl Found<'_> {
    /// How far the running speed is from `b`, 0 inside it.
    fn away(&self, b: &Band) -> f64 {
        (b.from - self.running).max(self.running - b.to).max(0.0)
    }

    fn values(&self) -> FormValues {
        let row = |b: &Band| -> Vec<FormCell> {
            vec![
                per_minute(b.from).into(),
                per_minute(b.to).into(),
                match b.growth > 0.0 {
                    true => (std::f64::consts::LN_2 / b.growth).into(),
                    false => "-".to_owned().into(),
                },
                per_minute(b.at).into(),
            ]
        };
        let grown = self.growth.iter().map(|g| [per_minute(g[0]), g[1]]);
        let mut out = FormValues::of(&UNEVEN_SHAFT)
            .number("running_growth", self.running_growth)
            .number("off_round", self.stiffer())
            .number("mass", self.mass)
            .table("bands", self.bands.iter().map(row).collect())
            .chart("growth", vec![("Growth".to_owned(), grown.collect())]);
        let away = |b: &&Band| self.away(b);
        let near = (self.bands.iter()).min_by(|a, b| away(a).total_cmp(&away(b)));
        if let Some(b) = near {
            out = out
                .number("band_from", per_minute(b.from))
                .number("band_to", per_minute(b.to));
        }
        if let Some(s) = &self.running_sag {
            out = out
                .number("running_twice", s.twice)
                .number("running_sag", s.sag);
        }
        if !self.under_weight.is_empty() {
            let line = |of: fn(&Sagging) -> f64| {
                let all = self.under_weight.iter();
                all.map(|s| [per_minute(s.speed), of(s)]).collect()
            };
            out = out.chart(
                "twice",
                vec![
                    ("Swing twice a turn".to_owned(), line(|s| s.twice)),
                    ("Sag".to_owned(), line(|s| s.sag)),
                ],
            );
            if let Some(peak) = self.peak() {
                out = out.number("weight_speed", per_minute(peak));
            }
        }
        for (weight, said) in self.said(near) {
            out = out.say(weight, said);
        }
        out
    }

    /// How much stiffer the hard way is than the easy one, 0 for a round
    /// shaft.
    fn stiffer(&self) -> f64 {
        2.0 * self.off_round / (1.0 - self.off_round)
    }

    /// The first speed at which the weight shakes it more than at the speeds
    /// beside; `None` when the shaft is round.
    fn peak(&self) -> Option<f64> {
        if self.off_round == 0.0 {
            return None;
        }
        let peak = |w: &&[Sagging]| w[1].twice > w[0].twice && w[1].twice > w[2].twice;
        self.under_weight.windows(3).find(peak).map(|w| w[1].speed)
    }

    fn said(&self, near: Option<&Band>) -> Vec<(Weight, String)> {
        let mut out = Vec::new();
        if self.off_round == 0.0 {
            let said = "The shaft is round: nothing here differs from a Rotor Dynamics study.";
            out.push((Weight::Note, said.to_owned()));
        } else {
            out.push((
                Weight::Note,
                format!(
                    "The least round piece of the shaft is {:.1} % stiffer one way than the other.",
                    100.0 * self.stiffer()
                ),
            ));
        }
        if self.running_growth > 0.0 {
            let doubles = std::f64::consts::LN_2 / self.running_growth;
            out.push((
                Weight::Critical,
                format!(
                    "At the running speed it swings up by itself and doubles its swing every \
                     {doubles:.3} s. Balancing does not help: run at another speed, make the shaft \
                     rounder or damp its bearings."
                ),
            ));
            return out;
        }
        match near {
            Some(b) if self.away(b) < CLOSE * self.running => out.push((
                Weight::Warning,
                format!(
                    "The running speed is close to where it swings up by itself, {:.0} to {:.0} \
                     1/min.",
                    per_minute(b.from),
                    per_minute(b.to)
                ),
            )),
            Some(b) if b.to < self.running => out.push((
                Weight::Note,
                format!(
                    "On the way up it passes speeds at which it swings up by itself, {:.0} to \
                     {:.0} 1/min: pass them quickly.",
                    per_minute(b.from),
                    per_minute(b.to)
                ),
            )),
            _ => out.push((
                Weight::Good,
                "Up to the running speed it does not swing up by itself.".to_owned(),
            )),
        }
        out
    }

    pub(super) fn computed(self, job: &Job, meshed: &[&Meshed]) -> Computed {
        let values = Values::Form(self.values());
        let drawn = skin_of(meshed);
        let fields = Fields {
            skin: Arc::new(Skin {
                nodes: drawn.nodes,
                triangles: drawn.triangles,
                parabolic: job.parabolic(),
                faces: Vec::new(),
            }),
            steps: Vec::new(),
        };
        Computed {
            values,
            elements: meshed.iter().map(|m| m.elements()).sum(),
            meshes: Vec::new(),
            parts: Parts {
                bodies: solved_bodies(self.bodies, &drawn.bodies),
                joints: Vec::new(),
                notes: self.notes,
            },
            fields: on_faces(fields, meshed),
        }
    }
}
