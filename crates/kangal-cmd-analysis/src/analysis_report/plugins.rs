// SPDX-License-Identifier: AGPL-3.0-or-later
//! What plugins computed and the part keeps, in the report on it
//! (docs/design/plugin-computations.md): what was put in, the numbers, the
//! tables and the charts, as they were when they were kept.

use super::figures::curve;
use super::{row, table_block, Report};
use crate::computation::Computation;
use crate::computed_shown::{chart, given_text, table, value_text};
use crate::table::{Cell, Table};
use kangal_report::{Block, KeyValue, Section, SectionKind};

impl Report<'_> {
    /// `None`: the part keeps no computation.
    pub(super) fn plugins(&self) -> Option<Section> {
        let source = self.sources.source.as_ref()?;
        let kept = source.designs.iter().flat_map(|d| &d.state.computations);
        let mut out = Section::named(
            SectionKind::Other,
            "plugin_computations",
            self.t("ana_rep_plugins"),
        );
        for c in kept {
            out.push(Block::Heading(c.name.clone()));
            out.blocks.extend(self.computed(c));
        }
        (!out.blocks.is_empty()).then_some(out)
    }

    fn computed(&self, c: &Computation) -> Vec<Block> {
        let by = format!("{} {}", c.of.plugin_name, c.of.version);
        let mut rows: Vec<KeyValue> = vec![row(self.t("ana_rep_plugin"), by)];
        let put_in = given_text(&c.of);
        if !put_in.is_empty() {
            rows.push(row(self.t("ana_rep_plugin_values"), put_in));
        }
        for r in &c.shown.results {
            rows.push(row(&r.head.name, value_text(r, self.f)));
        }
        let mut out = vec![rows.into()];
        for t in &c.shown.tables {
            let read = table(t, self.f);
            let cells = |r: Vec<String>| r.into_iter().map(Cell::text).collect();
            let own = Table {
                heads: read.heads,
                rows: read.rows.into_iter().map(cells).collect(),
            };
            out.push(table_block(&t.name, own));
        }
        for own in &c.shown.charts {
            out.push(curve(&own.name, chart(own, self.f)));
        }
        out
    }
}
