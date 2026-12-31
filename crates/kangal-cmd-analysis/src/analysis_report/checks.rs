// SPDX-License-Identifier: AGPL-3.0-or-later
//! The hand calculations of a study in the report (docs/design/
//! hand-calculation.md): what went in, both numbers, and what they mean.

use super::{note, row, table_block, Report};
use crate::analysis::{HandCheck, Study};
use crate::hand_check::{work, Worked};
use crate::i18n::tr;
use kangal_report::{Block, KeyValue, Level};

impl Report<'_> {
    pub(super) fn hand_checks(&self, study: &Study) -> Vec<Block> {
        let own = self.a.hand_checks.iter().filter(|h| h.study == study.id);
        own.flat_map(|h| match work(self.a, h, self.sources) {
            Some(worked) => self.hand_check(h, &worked),
            None => {
                let text = format!("{}: {}", h.name, self.t("ana_hand_unknown"));
                vec![note(Level::Warning, text)]
            }
        })
        .collect()
    }

    fn hand_check(&self, check: &HandCheck, w: &Worked) -> Vec<Block> {
        let words = self.words();
        let mut rows: Vec<KeyValue> = vec![
            row(self.t("f_ana_hand_kind"), tr(self.lang, w.formula.name)),
            row(self.t("f_ana_hand_formula"), w.formula.written),
            row(self.t("f_ana_hand_source"), w.formula.source),
        ];
        let inputs = w.asked().into_iter();
        rows.extend(
            inputs.map(|i| row(tr(self.lang, w.formula.inputs[i].name), w.input(i, &words))),
        );
        let mut out: Vec<Block> = vec![Block::Heading(check.name.clone()), rows.into()];
        out.push(table_block(self.t("f_ana_hand_results"), w.table(&words)));
        out.push(Block::Text(w.verdict(&words)));
        let doubts = w.doubts.iter();
        out.extend(doubts.map(|d| note(Level::Note, tr(self.lang, d))));
        out
    }
}
