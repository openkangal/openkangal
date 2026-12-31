// SPDX-License-Identifier: AGPL-3.0-or-later
//! The settings the modules registered: their order in the Options window
//! and the checks on them (docs/design/options.md).

use super::{Registrar, Registry};
use crate::options::{Row, RowKind};

impl Registrar {
    /// The rows by page, those of one group side by side, else in the order
    /// they were registered; what is wrong with them goes to `problems`.
    pub(super) fn ordered_settings(
        &mut self,
        has_text: &dyn Fn(&str) -> bool,
        problems: &mut Vec<String>,
    ) -> Vec<&'static Row> {
        let mut rows: Vec<&'static Row> = Vec::new();
        for row in std::mem::take(&mut self.settings) {
            if rows
                .iter()
                .any(|r| r.key == row.key || r.stored == row.stored)
            {
                problems.push(format!("the setting {} is registered twice", row.key));
                continue;
            }
            for key in [row.key, row.page.key, row.page.section, row.group] {
                if !has_text(key) {
                    problems.push(format!("the setting {} uses {key} without text", row.key));
                }
            }
            let sound = match row.kind {
                RowKind::Choice {
                    names,
                    labels,
                    default,
                } => names.len() == labels.len() && default < names.len(),
                RowKind::Whole { default, min, max } => (min..=max).contains(&default),
                RowKind::Length { default, min, max }
                | RowKind::Angle { default, min, max }
                | RowKind::Number { default, min, max } => (min..=max).contains(&default),
                _ => true,
            };
            if !sound {
                problems.push(format!("the default of setting {} is no value", row.key));
            }
            rows.push(row);
        }
        let groups: Vec<(&str, &str)> = rows.iter().map(|r| (r.page.key, r.group)).collect();
        rows.sort_by_key(|r| {
            let group = groups.iter().position(|g| *g == (r.page.key, r.group));
            (r.page.order, group)
        });
        rows
    }
}

impl Registry {
    /// Every setting, in the order of the Options window.
    pub fn settings(&self) -> &[&'static Row] {
        &self.settings
    }
}
