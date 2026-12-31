// SPDX-License-Identifier: AGPL-3.0-or-later
//! A study of heat in the report (docs/design/heat.md): how hot and how
//! cold it gets, what goes in and out, and how far that can be trusted.

use super::{note, row, table_block, Of, Report};
use crate::analysis::HeatValues;
use crate::analysis_sensors::ZERO_CELSIUS;
use crate::heat_tables::{current, terminals};
use crate::result_tables as tables;
use crate::units::Quantity as Q;
use kangal_report::{Block, Level};

/// Heat in and out that differ by more than this part are reported.
const BALANCED: f64 = 1e-3;
/// Of the views between faces, from this part on it is reported.
const BLIND: f64 = 0.01;
/// An estimated error of the flux from this part on is reported.
const COARSE: f64 = 0.1;

impl Report<'_> {
    fn degrees(&self, celsius: f64) -> String {
        self.f.result(Q::Temperature, celsius + ZERO_CELSIUS)
    }

    pub(super) fn heat_summary(&self, v: &HeatValues) -> Vec<Block> {
        let q = &v.quality;
        let power = |heat| self.f.result(v.measures(), heat);
        let percent = |part: f64| self.f.result_number(Q::Real, 100.0 * part);
        let said = [
            &*self.degrees(v.lowest),
            &self.degrees(v.highest),
            &power(q.into),
            &power(q.out),
        ];
        let mut out = vec![Block::Text(self.with("ana_rep_heat", &said))];
        if q.balance_error > BALANCED {
            let text = self.with("ana_rep_heat_balance", &[&percent(q.balance_error)]);
            out.push(note(Level::Warning, text));
        }
        if let Some(missed) = q.view_error.filter(|v| *v > BLIND) {
            let text = self.with("ana_rep_view_error", &[&percent(missed)]);
            out.push(note(Level::Note, text));
        }
        if q.flux_error > COARSE {
            let text = self.with("ana_rep_flux_error", &[&percent(q.flux_error)]);
            out.push(note(Level::Note, text));
        }
        out
    }

    pub(super) fn heat_results(&self, of: &Of, v: &HeatValues) -> Vec<Block> {
        let at = |at| format!("{} {}", self.t("ana_rep_at"), self.triple(Q::Length, at));
        let mut rows = vec![
            row(self.t("ana_highest"), self.degrees(v.highest)).note(at(v.highest_at)),
            row(self.t("ana_lowest"), self.degrees(v.lowest)).note(at(v.lowest_at)),
        ];
        if let Some((flux, place)) = v.max_flux.zip(v.max_flux_at) {
            let largest = row(self.t("f_ana_max_flux"), self.f.result(Q::HeatFlux, flux));
            rows.push(largest.note(at(place)));
        }
        for (key, value) in v.electric.iter().flat_map(|e| current(self.f, e)) {
            rows.push(row(self.t(key), value));
        }
        let flows = tables::heat_flows(&self.words(), Some(self.a), of.study, v);
        let mut out = vec![rows.into(), table_block(self.t("f_ana_heat_flows"), flows)];
        if let Some(e) = &v.electric {
            let terminals = terminals(&self.words(), of.study, e);
            out.push(table_block(self.t("f_ana_terminals"), terminals));
        }
        if v.is_over_time() {
            let moments = tables::moments(&self.words(), v);
            out.push(table_block(self.t("f_ana_moment"), moments));
        }
        out
    }
}
