// SPDX-License-Identifier: AGPL-3.0-or-later
//! The numbers of a buckling case in Results (docs/design/study-kinds.md,
//! "Buckling"): the first factor, and at which one the material yields.

use super::numbers::push_table;
use super::{Results, MODES};
use crate::analysis::BucklingValues;
use crate::command::{Field, FieldValue};
use crate::units::Quantity as Q;

impl Results {
    /// The loads times this bring the material to its strength.
    fn yields_at(&self, v: &BucklingValues) -> Option<f64> {
        let yields = self.solved.as_ref()?.yields();
        crate::analysis_sensors::safety(yields, v.max_von_mises)
    }

    pub(super) fn buckling_rows(&self, v: &BucklingValues, out: &mut Vec<Field>) {
        let mut row = |key, value| out.push(Field { key, value });
        match v.first() {
            Some(_) => row("f_ana_first_factor", FieldValue::Text),
            None => row("f_ana_note", FieldValue::Info("ana_note_no_buckling")),
        }
        if let Some(yields) = self.yields_at(v) {
            row("f_ana_yields_at", FieldValue::Text);
            if v.first().is_some_and(|first| yields < first) {
                row("f_ana_note", FieldValue::Info("ana_note_yields_first"));
            }
        }
        push_table(out, MODES, &self.tables.modes, Some(self.picture.step));
    }

    pub(super) fn buckling_text(&self, key: &str, v: &BucklingValues) -> String {
        let value = match key {
            "f_ana_first_factor" => v.first(),
            "f_ana_yields_at" => self.yields_at(v),
            _ => None,
        };
        value.map_or_else(String::new, |v| self.format.result_number(Q::Real, v))
    }
}
