// SPDX-License-Identifier: AGPL-3.0-or-later
//! Under More of a kept measure: after which feature a formula reads it
//! (docs/design/values.md). The bodies are then as they are just after that
//! feature, so what comes later may follow the measure.

use crate::command::{Cx, Field, FieldValue, ListRow, Pick};
use crate::doc::FeatureId;

pub(super) const AFTER: &str = "f_m_after";

#[derive(Default)]
pub(super) struct AfterList {
    /// The shapes of the document in the order of the tree.
    features: Vec<FeatureId>,
    /// The one chosen, or the one stored in the measure; none: the last one
    /// made before the measure.
    chosen: Option<FeatureId>,
    /// Where a measure without a choice stands.
    usual: Option<FeatureId>,
}

impl AfterList {
    pub(super) fn of(stored: Option<FeatureId>) -> AfterList {
        AfterList {
            chosen: stored,
            ..Default::default()
        }
    }

    pub(super) fn sync(&mut self, cx: &Cx, editing: Option<FeatureId>) {
        let shapes = cx.doc.state.features.iter();
        let shapes = shapes.filter(|f| f.kind.is_solid_feature());
        self.features = shapes.map(|f| f.id).collect();
        if self.chosen.is_some_and(|c| !self.features.contains(&c)) {
            self.chosen = None;
        }
        self.usual = match editing {
            Some(id) => cx.doc.measured_after(id),
            None => self.features.iter().max().copied(),
        };
    }

    pub(super) fn row(&self, is_kept: bool) -> Option<Field> {
        let at = self.chosen.or(self.usual);
        (is_kept && !self.features.is_empty()).then(|| Field {
            key: AFTER,
            value: FieldValue::List {
                rows: self.features.len(),
                selected: self.features.iter().position(|f| Some(*f) == at),
            },
        })
    }

    pub(super) fn rows(&self) -> Vec<ListRow> {
        let row = |id: &FeatureId| ListRow {
            key: "m_after_feature",
            items: vec![Pick::Feature(*id)],
            text: None,
        };
        self.features.iter().map(row).collect()
    }

    pub(super) fn select(&mut self, row: Option<usize>) {
        if let Some(id) = row.and_then(|r| self.features.get(r)) {
            self.chosen = Some(*id);
        }
    }

    /// What the measure stores.
    pub(super) fn chosen(&self) -> Option<FeatureId> {
        self.chosen
    }
}
