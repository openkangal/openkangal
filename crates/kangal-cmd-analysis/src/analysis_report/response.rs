// SPDX-License-Identifier: AGPL-3.0-or-later
//! A response case in the report (docs/design/response-cases.md): what it
//! is shaken by, the largest values, and whether enough natural motions
//! were taken.

use super::figures::curve;
use super::{note, row, Of, Report};
use crate::analysis::{Peak, ResponseValues};
use crate::commands::results::{brings, damped, naturals, room_words, several, ROOM};
use crate::commands::shaking::{swing_words, table_chart, table_key};
use crate::result_tables as tables;
use crate::units::Quantity as Q;
use kangal_report::{Block, KeyValue, Level};

impl Report<'_> {
    pub(super) fn response_summary(&self, of: &Of, v: &ResponseValues) -> Vec<Block> {
        let largest = [
            self.f.result(Q::Pressure, v.von_mises.value),
            self.f.result(Q::Length, v.displacement.value),
        ];
        let said = self.with("ana_rep_response", &[&largest[0], &largest[1]]);
        let mut out = vec![Block::Text(said)];
        if v.is_rms {
            out.push(note(Level::Note, self.t("ana_note_rms")));
        }
        let worst = tables::worst_at(&self.words(), of.study.kind, v);
        if !worst.is_empty() {
            out.push(Block::Text(self.with("ana_rep_worst", &[&worst])));
        }
        out
    }

    pub(super) fn response_results(&self, of: &Of, v: &ResponseValues) -> Vec<Block> {
        let f = self.f;
        let kind = of.study.kind;
        let largest = |key, value, p: &Peak| -> KeyValue {
            let place = format!("{} {}", self.t("ana_rep_at"), several(f, Q::Length, p.at));
            row(self.t(key), value).note(place)
        };
        let g = format!("{} g", f.result_number(Q::Real, v.acceleration.value));
        let mut rows = vec![
            largest(
                "f_ana_max_displacement",
                f.result(Q::Length, v.displacement.value),
                &v.displacement,
            ),
            largest(
                "f_ana_max_von_mises",
                f.result(Q::Pressure, v.von_mises.value),
                &v.von_mises,
            ),
            largest("f_ana_max_acceleration", g, &v.acceleration),
            row(self.t("f_ana_natural"), naturals(f, &v.frequencies)),
            row(self.t("ana_col_remainder"), format!("{:.0e}", v.remainder)),
        ];
        // What the natural motions take matters where they make the values.
        if !v.full {
            let taken = format!("{} %", f.result_number(Q::Real, 100.0 * v.taken));
            rows.insert(4, row(self.t("f_ana_taken"), taken));
        } else if !v.damped.is_empty() {
            rows.insert(4, row(self.t("f_ana_motions_damped"), damped(f, &v.damped)));
        }
        if let Some(room) = &v.room {
            let of =
                |(axis, key): (usize, &&'static str)| row(self.t(*key), room_words(f, room, axis));
            rows.extend(ROOM.iter().enumerate().map(of));
        }
        if !v.brings.is_empty() {
            rows.push(row(self.t("f_ana_response_brings"), brings(f, &v.brings)));
        }
        if of.study.swings_apart() {
            for l in of.study.acting_loads() {
                let own = swing_words(&of.study.swing_of(l.id), f);
                rows.push(row(&l.name, own));
            }
        }
        let mut out = vec![rows.into()];
        if let Some(key) = table_key(kind).filter(|_| of.study.curve.len() > 1) {
            let own = table_chart(kind, &of.study.curve, self.lang);
            out.push(curve(self.t(key), own));
        }
        if v.chart.len() > 1 {
            let own = tables::response_chart(&self.words(), kind, v);
            out.push(curve(self.t("f_ana_response_chart"), own));
        }
        out
    }
}
