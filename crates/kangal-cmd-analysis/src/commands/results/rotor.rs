// SPDX-License-Identifier: AGPL-3.0-or-later
//! The numbers of a rotor case in Results (docs/design/study-kinds.md,
//! "Rotors").

use super::numbers::push_table;
use super::Results;
use crate::analysis::{RotorValues, Speeds, Study, StudyKind};
use crate::command::{Field, FieldValue};
use crate::rotor_tables::is_undamped;
use crate::units::Quantity as Q;

/// The critical speeds; the shape shown is that of the chosen one.
pub(super) const CRITICALS: &str = "f_ana_criticals";
pub(super) const WHIRL_CHART: &str = "f_ana_whirl_chart";
pub(super) const MAP_CHART: &str = "f_ana_map_chart";
const CLEAR: &str = "f_ana_map_clear";
/// Of a line that twists: the torque at each place of it.
pub(super) const TWIST: &str = "f_ana_twist_torques";
pub(super) const TWIST_CHART: &str = "f_ana_twist_chart";

/// What `study` is looked at for.
pub(super) fn speeds(study: &Study) -> Speeds {
    match study.kind {
        StudyKind::Rotor(speeds) => speeds,
        _ => Speeds::USUAL,
    }
}

impl Results {
    pub(super) fn rotor_rows(&self, v: &RotorValues, out: &mut Vec<Field>) {
        let mut row = |key, value| out.push(Field { key, value });
        match v.first() {
            Some(_) => row("f_ana_first_critical", FieldValue::Text),
            None => {
                let key = match v.twist {
                    Some(_) => "ana_note_no_twist_critical",
                    None => "ana_note_no_critical",
                };
                row("f_ana_note", FieldValue::Info(key));
            }
        }
        if v.stable_up_to.is_some() {
            row("f_ana_stable_up_to", FieldValue::Text);
        }
        push_table(out, CRITICALS, &self.tables.modes, Some(self.picture.step));
        out.push(Field {
            key: WHIRL_CHART,
            value: FieldValue::Chart,
        });
        if !v.map.is_empty() {
            out.push(Field {
                key: MAP_CHART,
                value: FieldValue::Chart,
            });
            if self.tables.clear.is_some() {
                out.push(Field {
                    key: CLEAR,
                    value: FieldValue::Text,
                });
            }
        }
        if v.twist.as_ref().is_some_and(|t| !t.torques.is_empty()) {
            push_table(out, TWIST, &self.tables.twist, None);
            out.push(Field {
                key: TWIST_CHART,
                value: FieldValue::Chart,
            });
            if is_undamped(v) {
                let note = FieldValue::Info("ana_note_twist_undamped");
                out.push(Field {
                    key: "f_ana_note",
                    value: note,
                });
            }
        }
    }

    pub(super) fn rotor_text(&self, key: &str, v: &RotorValues) -> String {
        if key == CLEAR {
            return self.tables.clear.clone().unwrap_or_default();
        }
        let speed = match key {
            "f_ana_first_critical" => v.first(),
            "f_ana_stable_up_to" => v.stable_up_to,
            _ => None,
        };
        speed.map_or_else(String::new, |s| self.format.result(Q::AngularVelocity, s))
    }
}
