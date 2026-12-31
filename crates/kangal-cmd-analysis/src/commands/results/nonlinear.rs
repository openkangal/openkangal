// SPDX-License-Identifier: AGPL-3.0-or-later
//! The numbers of a nonlinear case in Results
//! (docs/design/nonlinear-case.md): its states, how far the loads came, and
//! the curve of the load.

use super::numbers::{push_table, several};
use super::Results;
use crate::analysis::NonlinearValues;
use crate::command::{Field, FieldValue};
use crate::result_tables::clean;
use crate::room_tables::OVER_LOAD;
use crate::units::Quantity as Q;

/// The states; the picture is of the chosen one.
pub(super) const STATES: &str = "f_ana_states";
pub(super) const LOAD_CURVE: &str = "f_ana_load_curve";
/// What the connections carry in the chosen state.
pub(super) const STATE_JOINTS: &str = "f_ana_state_joints";
pub(super) const CREEP_CURVE: &str = "f_ana_creep_curve";
pub(super) const TENSIONS: &str = "f_ana_bolt_curve";
/// Of a part drawn under its loads.
const AWAY: &str = "f_ana_free_away";
const MISS: &str = "f_ana_free_miss";

impl Results {
    pub(super) fn nonlinear_rows(&self, v: &NonlinearValues, out: &mut Vec<Field>) {
        let text = |key| Field {
            key,
            value: FieldValue::Text,
        };
        out.push(text(match v.steps.is_empty() {
            true => "f_ana_load_reached",
            false => "f_ana_steps_done",
        }));
        if v.ended.is_some() {
            out.push(text("f_ana_ended"));
        }
        for key in [
            "f_ana_plastic_most",
            "f_ana_yielded",
            "f_ana_applied",
            "f_ana_reaction",
        ] {
            out.push(text(key));
        }
        if v.creep_strain().is_some() {
            out.push(text("f_ana_creep_most"));
        }
        if v.free.is_some() {
            out.push(text(AWAY));
            out.push(text(MISS));
        }
        push_table(out, STATES, &self.tables.modes, Some(self.picture.step));
        push_table(out, STATE_JOINTS, &self.tables.state_joints, None);
        let mut chart = |key| {
            let value = FieldValue::Chart;
            out.push(Field { key, value });
        };
        chart(LOAD_CURVE);
        if self.tables.creep.is_some() {
            chart(CREEP_CURVE);
        }
        if self.tables.tensions.is_some() {
            chart(TENSIONS);
        }
        if self.tables.rooms.is_some() {
            chart(OVER_LOAD);
        }
    }

    pub(super) fn nonlinear_text(&self, key: &str, v: &NonlinearValues) -> String {
        let f = &self.format;
        let percent = |part: f64| format!("{} %", f.result_number(Q::Real, 100.0 * part));
        let length = |v: Option<f64>| v.map_or_else(String::new, |v| f.result(Q::Length, v));
        let free = v.free.as_ref();
        match key {
            AWAY => length(free.map(|s| s.away.value)),
            MISS => length(free.and_then(|s| s.misses.last().copied())),
            "f_ana_load_reached" | "f_ana_steps_done" => f.result_number(Q::Real, v.reached),
            "f_ana_ended" => v.ended.clone().unwrap_or_default(),
            "f_ana_plastic_most" => percent(v.most(|s| s.plastic_strain).value),
            "f_ana_creep_most" => percent(v.creep_strain().unwrap_or(0.0)),
            "f_ana_yielded" => percent(v.yielded),
            "f_ana_applied" => several(f, Q::Force, clean(v.applied)),
            "f_ana_reaction" => several(f, Q::Force, clean(v.reaction)),
            _ => String::new(),
        }
    }
}
