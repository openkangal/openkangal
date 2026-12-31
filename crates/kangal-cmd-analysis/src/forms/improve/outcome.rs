// SPDX-License-Identifier: AGPL-3.0-or-later
//! The body with its faces moved: what became better, its picture, and what goes
//! on into the part.

use super::Asked;
use crate::analysis::{FormValues, Values, Weight, IMPROVE};
use crate::analysis_fields::Fields;
use crate::engines::{on_faces, Computed, Parts};
use crate::implicit::StoredGrid;
use crate::units::{NumberFormat, Quantity};
use kangal_analysis::adjoint::{Aim, Ended, Moved, Round};
use kangal_analysis::StaticResult;
use kangal_voxel::Dense;

/// Less than this part is no gain worth a new shape.
const GAIN: f64 = 0.01;

pub(super) struct Found<'a> {
    pub(super) asked: &'a Asked,
    /// What the faces add to the distance of the body.
    pub(super) change: Dense<f32>,
    pub(super) done: &'a Moved,
    /// kg/m³.
    pub(super) density: f64,
    /// Has the mesh parabolic elements?
    pub(super) parabolic: bool,
}

fn short(v: f64) -> String {
    NumberFormat::default().result(Quantity::Real, v)
}

impl Found<'_> {
    fn verdict(&self, out: FormValues) -> FormValues {
        let (first, last) = (self.done.first(), self.done.last());
        let (unit, name) = (self.asked.what.unit(), self.asked.name);
        let of = |a: f64, b: f64| 100.0 * (b / a - 1.0);
        let (value, volume) = (of(first.value, last.value), of(first.volume, last.volume));
        let text = format!(
            "The {name} went from {} to {} {unit} ({value:+.1} %), the mass by {volume:+.1} %, \
             in {} computed steps.",
            short(first.value),
            short(last.value),
            self.done.rounds.len() - 1
        );
        let gained = match self.asked.aim {
            Aim::Smaller { .. } => -value,
            Aim::Lighter { .. } => -volume,
        };
        let mut out = match gained > 100.0 * GAIN {
            true => out.say(Weight::Good, text),
            false => out
                .say(Weight::Note, text)
                .say(Weight::Note, "Moving these faces helps little here."),
        };
        let limit = match self.asked.aim {
            Aim::Smaller { volume } => last.volume > 1.002 * volume * first.volume,
            Aim::Lighter { most } => most.is_some_and(|m| last.value > 1.002 * m),
        };
        if limit {
            out = out.say(
                Weight::Warning,
                "The limit is not reached: let the faces go farther, choose more of them, or \
                 compute more steps.",
            );
        }
        let why = match self.done.ended {
            Ended::Settled => "No small movement of these faces makes it better any more.",
            Ended::Small => "It stopped where no step was better than the last one.",
            Ended::Steps => "All steps were used: more of them may bring more.",
        };
        out = out.say(Weight::Note, why);
        if self.done.farthest > 0.95 * self.asked.farthest() {
            out = out.say(
                Weight::Note,
                "The faces went as far as they may: farther may bring more.",
            );
        }
        out.say(
            Weight::Note,
            "The numbers are those of the mesh that went along with the faces: put the body into \
             the part and check it in a static case.",
        )
    }

    fn values(&self) -> FormValues {
        let (first, last) = (self.done.first(), self.done.last());
        let line = |of: fn(&Round) -> f64, first: f64| -> Vec<[f64; 2]> {
            let kept = self.done.rounds.iter().enumerate().filter(|r| r.1.kept);
            kept.map(|(n, r)| [n as f64, 100.0 * of(r) / first])
                .collect()
        };
        let lines = vec![
            ("result".to_owned(), line(|r| r.value, first.value)),
            ("mass".to_owned(), line(|r| r.volume, first.volume)),
        ];
        let out = FormValues::of(&IMPROVE)
            .number("after", last.value)
            .number("before", first.value)
            .number("mass", 1e-9 * self.density * last.volume)
            .number("added", 100.0 * (last.volume / first.volume - 1.0))
            .number("moved", self.done.farthest)
            .number("voxel", self.change.frame().cell)
            .chart("rounds", lines);
        let out = self.verdict(out);
        if self.done.farthest == 0.0 {
            return out;
        }
        match StoredGrid::field(&self.change) {
            Ok(grid) => out.with_body(grid),
            Err(e) => out.say(
                Weight::Warning,
                format!("The body is too large to go into the part: {e}."),
            ),
        }
    }

    pub(super) fn computed(self, result: StaticResult) -> Computed {
        let elements = result.elements;
        let parabolic = self.parabolic;
        Computed {
            values: Values::Form(self.values()),
            elements,
            meshes: Vec::new(),
            parts: Parts {
                notes: self.done.remarks.clone(),
                ..Parts::default()
            },
            fields: on_faces(Fields::of_static(result, parabolic), &[&self.done.meshed]),
        }
    }
}
