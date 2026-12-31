// SPDX-License-Identifier: AGPL-3.0-or-later
//! The numbers of a response case in Results
//! (docs/design/response-cases.md, "Largest values").

use super::numbers::several;
use super::room::{room_words, ROOM};
use super::Results;
use crate::analysis::{DampedMotion, ResponseValues};
use crate::command::{Field, FieldValue};
use crate::units::{NumberFormat, Quantity as Q};

/// Which natural motions bring how much.
const BRINGS: &str = "f_ana_response_brings";
pub(super) const RESPONSE_CHART: &str = "f_ana_response_chart";

/// The first of the natural frequencies: the higher ones say little.
pub(crate) fn naturals(f: &NumberFormat, all: &[f64]) -> String {
    const SAID: usize = 5;
    let said = f.result_list(Q::Frequency, &all[..all.len().min(SAID)]);
    let more = if all.len() > SAID { ", ..." } else { "" };
    format!("{said}{more}{}", f.result_suffix(Q::Frequency))
}

/// The natural motions that bring the most where it moves most.
pub(crate) fn brings(f: &NumberFormat, all: &[[f64; 2]]) -> String {
    let said = |[own, part]: &[f64; 2]| {
        let part = f.result_number(Q::Real, 100.0 * part);
        format!("{} ({part} %)", f.result(Q::Frequency, *own))
    };
    all.iter().map(said).collect::<Vec<_>>().join(", ")
}

/// The first of the motions with damping: how often each swings and its share
/// of the critical damping.
pub(crate) fn damped(f: &NumberFormat, all: &[DampedMotion]) -> String {
    const SAID: usize = 5;
    let said = |m: &DampedMotion| {
        let share = f.result_number(Q::Real, 100.0 * m.ratio());
        format!("{} ({share} %)", f.result(Q::Frequency, m.frequency))
    };
    let mut out: Vec<String> = all.iter().take(SAID).map(said).collect();
    if all.len() > SAID {
        out.push("...".into());
    }
    out.join(", ")
}

impl Results {
    pub(super) fn response_rows(&self, v: &ResponseValues, out: &mut Vec<Field>) {
        let mut row = |key, value| out.push(Field { key, value });
        if !v.enough {
            row("f_ana_note", FieldValue::Info("ana_note_few_modes"));
        }
        if v.is_rms {
            row("f_ana_note", FieldValue::Info("ana_note_rms"));
        }
        for key in [
            "f_ana_max_displacement",
            "f_ana_max_displacement_at",
            "f_ana_max_von_mises",
            "f_ana_max_von_mises_at",
            "f_ana_max_acceleration",
            "f_ana_max_acceleration_at",
        ] {
            row(key, FieldValue::Text);
        }
        if v.worst.is_some() {
            row("f_shake_worst_at", FieldValue::Text);
        }
        if v.room.is_some() {
            ROOM.iter().for_each(|key| row(*key, FieldValue::Text));
        }
        row("f_ana_natural", FieldValue::Text);
        if v.full {
            if !v.damped.is_empty() {
                row("f_ana_motions_damped", FieldValue::Text);
            }
        } else {
            row("f_ana_taken", FieldValue::Text);
        }
        if !v.brings.is_empty() {
            row(BRINGS, FieldValue::Text);
        }
        if v.chart.len() > 1 {
            row(RESPONSE_CHART, FieldValue::Chart);
        }
    }

    pub(super) fn response_text(&self, key: &str, v: &ResponseValues) -> String {
        let f = &self.format;
        let at = |place| several(f, Q::Length, place);
        if let (Some(axis), Some(room)) = (ROOM.iter().position(|k| *k == key), &v.room) {
            return room_words(f, room, axis);
        }
        match key {
            "f_ana_max_displacement" => f.result(Q::Length, v.displacement.value),
            "f_ana_max_displacement_at" => at(v.displacement.at),
            "f_ana_max_von_mises" => f.result(Q::Pressure, v.von_mises.value),
            "f_ana_max_von_mises_at" => at(v.von_mises.at),
            "f_ana_max_acceleration" => {
                format!("{} g", f.result_number(Q::Real, v.acceleration.value))
            }
            "f_ana_max_acceleration_at" => at(v.acceleration.at),
            "f_shake_worst_at" => self.tables.worst.clone(),
            "f_ana_natural" => naturals(f, &v.frequencies),
            "f_ana_motions_damped" => damped(f, &v.damped),
            BRINGS => brings(f, &v.brings),
            "f_ana_taken" => format!("{} %", f.result_number(Q::Real, 100.0 * v.taken)),
            _ => String::new(),
        }
    }
}
