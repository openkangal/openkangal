// SPDX-License-Identifier: AGPL-3.0-or-later
//! The numbers, the chart and the cycles of a fatigue case in Results
//! (docs/design/study-kinds.md, "Fatigue").

use super::numbers::push_table;
use super::Results;
use crate::analysis::FatigueValues;
use crate::analysis_sensors::ZERO_CELSIUS;
use crate::command::{Field, FieldValue};
use crate::i18n::tr;
use crate::units::Quantity as Q;

/// The life over the loads, and the cycles at the worst place.
pub(super) const OVER_LOAD: &str = "f_ana_life_over_load";
pub(super) const CYCLES: &str = "f_ana_counted_cycles";

impl Results {
    pub(super) fn fatigue_rows(&self, v: &FatigueValues, out: &mut Vec<Field>) {
        let holds = match v {
            v if v.uncertain => "ana_note_life_uncertain",
            v if v.damage < 1.0 => "ana_note_life_holds",
            _ => "ana_note_life_fails",
        };
        out.push(Field {
            key: "f_ana_note",
            value: FieldValue::Info(holds),
        });
        let rows = [
            ("ana_fatigue_safety", true),
            ("ana_life", true),
            ("ana_damage", true),
            ("f_ana_worst_at", true),
            ("f_ana_worst_temperature", v.temperature.is_some()),
            ("f_ana_life_between", v.shortest.is_some()),
            ("f_ana_life_turns", v.turns.is_some()),
        ];
        out.extend(rows.iter().filter(|r| r.1).map(|r| Field {
            key: r.0,
            value: FieldValue::Text,
        }));
        if v.over_load.len() > 1 {
            out.push(Field {
                key: OVER_LOAD,
                value: FieldValue::Chart,
            });
        }
        push_table(out, CYCLES, &self.tables.cycles, None);
    }

    pub(super) fn fatigue_text(&self, key: &str, v: &FatigueValues) -> String {
        let f = &self.format;
        let number = |v| f.result_number(Q::Real, v);
        let life =
            |l: Option<f64>| l.map_or_else(|| tr(self.lang, "ana_life_endless").to_owned(), number);
        match key {
            "ana_fatigue_safety" => number(v.safety),
            "ana_life" => life(v.life),
            "ana_damage" => number(v.damage),
            "f_ana_worst_at" => {
                format!(
                    "{}{}",
                    f.result_list(Q::Length, &v.at),
                    f.result_suffix(Q::Length)
                )
            }
            "f_ana_worst_temperature" => (v.temperature)
                .map_or_else(String::new, |t| f.result(Q::Temperature, t + ZERO_CELSIUS)),
            "f_ana_life_turns" => (v.turns).map_or_else(String::new, |a| f.result(Q::Angle, a)),
            "f_ana_life_between" => format!("{} ... {}", life(v.shortest), life(v.longest)),
            _ => String::new(),
        }
    }
}
