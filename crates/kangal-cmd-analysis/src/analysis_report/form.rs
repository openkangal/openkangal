// SPDX-License-Identifier: AGPL-3.0-or-later
//! A described kind in the report (docs/patterns/study-kinds.md).

use super::figures::curve;
use super::{note, row, table_block, Report};
use crate::analysis::{FormValues, Weight};
use crate::forms::{chart, table};
use kangal_report::{Block, KeyValue, Level};

impl Report<'_> {
    pub(super) fn form_summary(&self, v: &FormValues) -> Vec<Block> {
        let said = v.said.iter().map(|s| match s.weight {
            Weight::Good => Block::Text(s.text.clone()),
            Weight::Note => note(Level::Note, &s.text),
            Weight::Warning => note(Level::Warning, &s.text),
            Weight::Critical => note(Level::Critical, &s.text),
        });
        said.collect()
    }

    pub(super) fn form_results(&self, v: &FormValues) -> Vec<Block> {
        let Some(form) = v.known() else {
            return Vec::new();
        };
        let words = self.words();
        let mut rows: Vec<KeyValue> = Vec::new();
        for g in form.kind.gives.numbers {
            let all = v.numbers.get(g.id).map_or(&[][..], Vec::as_slice);
            let list = self.f.result_list(g.quantity, all);
            if !all.is_empty() {
                let value = format!("{list}{}", self.f.result_suffix(g.quantity));
                rows.push(row(self.t(g.name), value));
            }
        }
        let mut out = vec![rows.into()];
        for t in form.tables {
            let own = v.tables.get(t.id).filter(|r| !r.is_empty());
            out.extend(own.map(|r| table_block(self.t(t.name), table(&words, t, r))));
        }
        for c in form.charts {
            let own = v.charts.get(c.id).filter(|l| !l.is_empty());
            out.extend(own.map(|l| curve(self.t(c.name), chart(&words, c, l))));
        }
        out
    }
}
