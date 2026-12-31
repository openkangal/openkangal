// SPDX-License-Identifier: AGPL-3.0-or-later
//! A drop or an impact in the report (docs/design/impact-cases.md).

use super::figures::curve;
use super::{note, row, table_block, Report};
use crate::analysis::{BlowTrust, ImpactValues, ShieldVerdict};
use crate::blow_words::{energy_off, left_text, shield_text, LEFT, SHIELD};
use crate::result_tables as tables;
use crate::room_tables::{pressures, OVER_TIME};
use crate::units::Quantity as Q;
use kangal_report::{Block, Level};

impl Report<'_> {
    pub(super) fn impact_summary(&self, v: &ImpactValues) -> Vec<Block> {
        let number = |v| self.f.result_number(Q::Real, v);
        let force = self.f.result(Q::Force, v.hardest().force);
        let stress = self.f.result(Q::Pressure, v.von_mises.value);
        let strain = number(100.0 * v.plastic_strain().value);
        let said = [number(v.speed), force, stress, strain];
        let said = said.each_ref().map(String::as_str);
        let mut out = vec![Block::Text(self.with("ana_rep_blow", &said))];
        let usable = !v.broke_down();
        if let Some(why) = v.ended.as_ref().filter(|_| !usable) {
            out.push(note(Level::Critical, why.clone()));
        }
        if let Some(s) = v.shield.as_ref().filter(|_| usable) {
            let level = match s.verdict() {
                ShieldVerdict::Held if s.over => Level::Note,
                ShieldVerdict::Held | ShieldVerdict::Bulged => Level::Warning,
                ShieldVerdict::Torn | ShieldVerdict::Through => Level::Critical,
            };
            // With "so far" when the blow was not over.
            let text = shield_text(SHIELD[0], s, self.f, self.lang).unwrap_or_default();
            let said = format!("{}: {text}", self.t(SHIELD[0]));
            out.push(note(level, said));
        }
        if v.broken > 0.0 {
            let part = number(100.0 * v.broken);
            let said = self.with("ana_rep_blow_breaks", &[&part]);
            out.push(note(Level::Critical, said));
        }
        if let Some(q) = v.quality.as_ref().filter(|q| q.trust != BlowTrust::Good) {
            let level = match q.trust {
                BlowTrust::Poor => Level::Critical,
                _ => Level::Warning,
            };
            let doubts = q.doubts.join("; ");
            out.push(note(level, format!("{}: {doubts}", self.t(q.trust.key()))));
        }
        out
    }

    pub(super) fn impact_results(&self, v: &ImpactValues) -> Vec<Block> {
        let number = |v| self.f.result_number(Q::Real, v);
        let percent = |part: f64| format!("{} %", number(100.0 * part));
        let words = self.words();
        let mut rows = vec![row(self.t("f_ana_energy_taken"), percent(v.taken()))];
        let usable = !v.broke_down();
        if usable && v.left.is_none() {
            rows.push(row(self.t("f_ana_rebound"), percent(v.rebound)));
        }
        if let Some([force, _]) = v.hardest_filtered() {
            let force = self.f.result(Q::Force, force);
            rows.insert(0, row(self.t("f_ana_blow_filtered"), force));
        }
        if let Some([from, to]) = v.contact {
            let time = format!("{} - {} ms", number(from), number(to));
            rows.insert(0, row(self.t("f_ana_touches"), time));
        }
        if let Some(s) = v.shield.as_ref().filter(|_| usable) {
            let said = SHIELD.map(|key| (key, shield_text(key, s, self.f, self.lang)));
            let said = said
                .into_iter()
                .filter_map(|(key, text)| Some(row(self.t(key), text?)));
            rows.extend(said);
        }
        if let Some(l) = v.left.as_ref().filter(|_| usable) {
            let said = LEFT.map(|key| (key, left_text(key, l, self.f)));
            let said = said
                .into_iter()
                .filter_map(|(key, text)| Some(row(self.t(key), text?)));
            rows.extend(said);
        }
        if let Some(q) = &v.quality {
            let trust = self.t(q.trust.key()).to_owned();
            rows.push(row(self.t("f_ana_blow_trust"), trust));
            let off = energy_off(q, self.f, self.lang);
            rows.push(row(self.t("f_ana_blow_balance"), off));
        }
        let mut out: Vec<Block> = vec![rows.into()];
        if usable && v.shield.is_some() {
            out.push(table_block(
                self.t("f_ana_shields"),
                tables::shields(&words, v),
            ));
        }
        if usable && !v.bearings.is_empty() {
            out.push(table_block(
                self.t("f_ana_pushed_bearings"),
                tables::pushed_bearings(&words, v),
            ));
        }
        out.extend([
            table_block(
                self.t("f_ana_blow_moments"),
                tables::blow_moments(&words, v),
            ),
            curve(self.t("f_ana_blow_forces"), tables::force_chart(&words, v)),
            curve(self.t("f_ana_energies"), tables::energy_chart(&words, v)),
        ]);
        if let Some(chart) = pressures(&words, "ana_moment_ms", &v.rooms) {
            out.push(curve(self.t(OVER_TIME), chart));
        }
        out
    }
}
