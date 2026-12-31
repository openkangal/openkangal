// SPDX-License-Identifier: AGPL-3.0-or-later
//! The numbers of a study of heat in Results (docs/design/heat.md).

use super::numbers::push_table;
use super::Results;
use crate::analysis::{HeatValues, Shown, Values};
use crate::analysis_sensors::ZERO_CELSIUS;
use crate::command::{Cx, Field, FieldValue};
use crate::heat_tables::current;
use crate::units::Quantity as Q;

/// The moments of a study over time; the one shown is chosen.
pub(super) const MOMENTS: &str = "f_ana_moment";
/// The list of the heat through each load.
pub(super) const HEAT_FLOWS: &str = "f_ana_heat_flows";

/// The voltage and the current at each load that drives one.
pub(super) const TERMINALS: &str = "f_ana_terminals";
const VIEWS: &str = "f_ana_view_error";

impl Results {
    pub(super) fn heat_rows(&self, v: &HeatValues, out: &mut Vec<Field>) {
        let rows = [
            ("f_ana_highest", true),
            ("f_ana_highest_at", true),
            ("f_ana_lowest", true),
            ("f_ana_lowest_at", true),
            ("f_ana_max_flux", v.max_flux.is_some()),
            ("f_ana_heat_balance", true),
            (VIEWS, v.quality.view_error.is_some()),
        ];
        let current = v.electric.iter().flat_map(|e| current(&self.format, e));
        let keys = rows.iter().filter(|r| r.1).map(|r| r.0);
        out.extend(keys.chain(current.map(|r| r.0)).map(|key| Field {
            key,
            value: FieldValue::Text,
        }));
        push_table(out, MOMENTS, &self.tables.modes, Some(self.picture.step));
    }

    /// The step the movement is at; the colours stay the same all the time.
    pub(super) fn follow(&mut self, cx: &Cx) {
        if self.movement.by_steps {
            // What shows the whole course is no part of it.
            let (all, moments) = self
                .solved
                .as_ref()
                .map_or((0, 0), |s| (s.fields.steps.len(), s.fields.moments().len()));
            if let Some(at) = self.movement.step(moments) {
                self.picture.step = all - moments + at;
                self.draw(cx);
            }
            return;
        }
        let Some(Values::Heat(v)) = self.solution.as_ref().map(|s| &s.values) else {
            return;
        };
        let Some(at) = self.movement.step(v.moments.len()) else {
            return;
        };
        self.picture.step = at;
        // Only the last moment has a voltage and a current.
        if matches!(self.picture.shown, Shown::Voltage | Shown::Current) {
            self.picture.shown = Shown::Temperature;
            self.picture.colours.range = None;
        }
        let all = [v.lowest, v.highest].map(|celsius| celsius + ZERO_CELSIUS);
        if self.picture.shown == Shown::Temperature && all[1] > all[0] {
            self.picture.colours.range.get_or_insert(all);
        }
        self.draw(cx);
    }

    pub(super) fn heat_text(&self, key: &str, v: &HeatValues) -> String {
        let f = &self.format;
        let degrees = |celsius: f64| f.result(Q::Temperature, celsius + ZERO_CELSIUS);
        let place = |at: [f64; 3]| {
            let numbers = f.result_list(Q::Length, &at);
            format!("{numbers}{}", f.result_suffix(Q::Length))
        };
        match key {
            "f_ana_highest" => degrees(v.highest),
            "f_ana_highest_at" => place(v.highest_at),
            "f_ana_lowest" => degrees(v.lowest),
            "f_ana_lowest_at" => place(v.lowest_at),
            "f_ana_max_flux" => (v.max_flux).map_or_else(String::new, |q| f.result(Q::HeatFlux, q)),
            "f_ana_heat_balance" => format!(
                "{} / {}",
                f.result(v.measures(), v.quality.into),
                f.result(v.measures(), v.quality.out)
            ),
            VIEWS => {
                let part = v.quality.view_error.unwrap_or_default();
                format!("{} %", f.result_number(Q::Real, 100.0 * part))
            }
            key => {
                let all = v.electric.iter().flat_map(|e| current(f, e));
                let own = all.into_iter().find(|r| r.0 == key);
                own.map_or_else(String::new, |r| r.1)
            }
        }
    }
}
