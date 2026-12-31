// SPDX-License-Identifier: AGPL-3.0-or-later
//! A nonlinear case in the report (docs/design/nonlinear-case.md): how far
//! the loads came, what has yielded, and the way there.

use super::figures::curve;
use super::{note, row, table_block, Of, Report};
use crate::analysis::{NonlinearValues, StudyKind};
use crate::commands::results::several;
use crate::nonlinear_tables as tables;
use crate::result_tables::clean;
use crate::room_tables::{pressures, OVER_LOAD};
use crate::units::Quantity as Q;
use kangal_report::{Block, Level};

impl Report<'_> {
    pub(super) fn nonlinear_summary(&self, of: &Of, v: &NonlinearValues) -> Vec<Block> {
        let number = |v| self.f.result_number(Q::Real, v);
        let strain = number(100.0 * v.most(|s| s.plastic_strain).value);
        let StudyKind::Nonlinear(asked) = of.study.kind else {
            return Vec::new();
        };
        if !v.steps.is_empty() {
            let all = v.steps.len().to_string();
            return vec![match v.ended {
                None => Block::Text(self.with("ana_rep_steps_all", &[&all, &strain])),
                Some(_) => {
                    let done = number(v.reached);
                    let said = self.with("ana_rep_steps_ended", &[&done, &all, &strain]);
                    note(Level::Critical, said)
                }
            }];
        }
        if v.ended.is_none() {
            let said = self.with("ana_rep_carried", &[&number(asked.times), &strain]);
            return vec![Block::Text(said)];
        }
        // Less than the loads as they are is a part that fails.
        let level = if v.reached < 1.0 {
            Level::Critical
        } else {
            Level::Note
        };
        let said = self.with("ana_rep_gives_way", &[&number(v.reached), &strain]);
        // Why it ended stands in the notes of the solution.
        vec![note(level, said)]
    }

    pub(super) fn nonlinear_results(&self, v: &NonlinearValues) -> Vec<Block> {
        let f = self.f;
        let words = self.words();
        let percent = format!("{} %", f.result_number(Q::Real, 100.0 * v.yielded));
        let force = |of| several(f, Q::Force, clean(of));
        let mut rows = vec![
            row(self.t("f_ana_yielded"), percent),
            row(self.t("f_ana_applied"), force(v.applied)),
            row(self.t("f_ana_reaction"), force(v.reaction)),
        ];
        if let Some(free) = &v.free {
            let miss = free.misses.last().copied().unwrap_or(0.0);
            let length = |v| f.result(Q::Length, v);
            rows.push(row(self.t("f_ana_free_away"), length(free.away.value)));
            rows.push(row(self.t("f_ana_free_miss"), length(miss)));
        }
        let mut out = vec![
            rows.into(),
            table_block(self.t("f_ana_states"), tables::states(&words, v)),
            curve(self.t("f_ana_load_curve"), tables::load_curve(&words, v)),
        ];
        if let Some(chart) = tables::creep_curve(&words, v) {
            out.push(curve(self.t("f_ana_creep_curve"), chart));
        }
        let last = v.states.len().saturating_sub(1);
        let joints = tables::joints(&words, self.a, v, last);
        if !joints.rows.is_empty() {
            out.push(table_block(self.t("ana_rep_state_joints"), joints));
        }
        if let Some(chart) = tables::tensions(&words, self.a, v) {
            out.push(curve(self.t("f_ana_bolt_curve"), chart));
        }
        if let Some(chart) = pressures(&words, tables::counted(v), &v.rooms) {
            out.push(curve(self.t(OVER_LOAD), chart));
        }
        out
    }
}
