// SPDX-License-Identifier: AGPL-3.0-or-later
//! A fatigue case in the report (docs/design/study-kinds.md, "Fatigue").

use super::{note, row, table_block, Of, Report};
use crate::analysis::{FatigueValues, Reserve, StudyKind};
use crate::analysis_sensors::ZERO_CELSIUS;
use crate::commands::shaking::{table_chart, table_key};
use crate::fatigue_tables;
use crate::units::Quantity as Q;
use kangal_report::{Block, Level};

impl Report<'_> {
    fn life(&self, life: Option<f64>) -> String {
        let number = |l| self.f.result_number(Q::Real, l);
        life.map_or_else(|| self.t("ana_life_endless").to_owned(), number)
    }

    pub(super) fn fatigue_summary(&self, of: &Of, v: &FatigueValues) -> Block {
        let (wanted, reserve) = match of.study.kind {
            StudyKind::Fatigue(asked) => (asked.wanted, asked.judged.reserve),
            _ => (0.0, Reserve::Loads),
        };
        let swing = reserve == Reserve::Amplitude;
        let number = |v| self.f.result_number(Q::Real, v);
        let (level, key) = match v {
            v if v.uncertain => (Level::Warning, "ana_rep_life_uncertain"),
            v if v.damage < 1.0 && swing => (Level::Note, "ana_rep_life_holds_swing"),
            v if v.damage < 1.0 => (Level::Note, "ana_rep_life_holds"),
            _ if swing => (Level::Critical, "ana_rep_life_fails_swing"),
            _ => (Level::Critical, "ana_rep_life_fails"),
        };
        note(level, self.with(key, &[&number(wanted), &number(v.safety)]))
    }

    pub(super) fn fatigue_results(&self, of: &Of, v: &FatigueValues) -> Vec<Block> {
        let number = |v| self.f.result_number(Q::Real, v);
        let at = format!("{} {}", self.t("ana_rep_at"), self.triple(Q::Length, v.at));
        let mut rows = vec![
            row(self.t("ana_fatigue_safety"), number(v.safety)).note(at),
            row(self.t("ana_life"), self.life(v.life)),
            row(self.t("ana_damage"), number(v.damage)),
        ];
        if v.shortest.is_some() {
            let between = format!("{} ... {}", self.life(v.shortest), self.life(v.longest));
            rows.push(row(self.t("f_ana_life_between"), between));
        }
        if let Some(t) = v.temperature {
            let there = self.f.result(Q::Temperature, t + ZERO_CELSIUS);
            rows.push(row(self.t("f_ana_worst_temperature"), there));
        }
        if let Some(angle) = v.turns {
            rows.push(row(
                self.t("f_ana_life_turns"),
                self.f.result(Q::Angle, angle),
            ));
        }
        let mut out = vec![rows.into()];
        if v.over_load.len() > 1 {
            let chart = fatigue_tables::over_load(&self.words(), of.study.kind, v);
            out.push(super::figures::curve(self.t("f_ana_life_over_load"), chart));
        }
        let cycles = fatigue_tables::cycles(&self.words(), v);
        if !cycles.rows.is_empty() {
            out.push(table_block(self.t("f_ana_counted_cycles"), cycles));
        }
        let curve = &of.study.curve;
        if let Some(key) = table_key(of.study.kind).filter(|_| !curve.is_empty()) {
            let own = table_chart(of.study.kind, curve, self.lang);
            out.push(super::figures::curve(self.t(key), own));
        }
        out
    }
}
