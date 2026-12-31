// SPDX-License-Identifier: AGPL-3.0-or-later
//! What came out of a described kind in Results
//! (docs/patterns/study-kinds.md).

use super::numbers::push_table;
use super::Results;
use crate::analysis::{FormValues, Values};
use crate::command::{Chart, Field, FieldValue, FileRequest};

const VERDICT: &str = "f_ana_verdict";
/// Writes what other programs read of the result.
pub(super) const SAVE_FILE: &str = "f_ana_save_file";

impl Results {
    pub(super) fn form_rows(&self, v: &FormValues, out: &mut Vec<Field>) {
        let text = |key| Field {
            key,
            value: FieldValue::Text,
        };
        if !v.said.is_empty() {
            out.push(text(VERDICT));
        }
        let numbers = v.known().map_or(&[][..], |f| f.kind.gives.numbers);
        let given = numbers.iter().filter(|g| v.numbers.contains_key(g.id));
        out.extend(given.map(|g| text(g.name)));
        for (form, table) in &self.tables.of_form.tables {
            let selected = form.of_steps.then_some(self.picture.step);
            push_table(out, form.name, table, selected);
        }
        if v.file.as_ref().is_some_and(|f| f.known().is_some()) {
            let value = FieldValue::Button { enabled: true };
            out.push(Field {
                key: SAVE_FILE,
                value,
            });
        }
        let charts = self.tables.of_form.charts.iter();
        out.extend(charts.map(|(key, _)| Field {
            key,
            value: FieldValue::Chart,
        }));
    }

    pub(super) fn form_text(&self, key: &str, v: &FormValues) -> String {
        if key == VERDICT {
            let all: Vec<&str> = v.said.iter().map(|s| s.text.as_str()).collect();
            return all.join("\n");
        }
        let numbers = v.known().map_or(&[][..], |f| f.kind.gives.numbers);
        let Some(given) = numbers.iter().find(|g| g.name == key) else {
            return String::new();
        };
        let all = v.numbers.get(given.id).map_or(&[][..], Vec::as_slice);
        let (f, q) = (&self.format, given.quantity);
        match all {
            [one] => f.result(q, *one),
            more => format!("{}{}", f.result_list(q, more), f.result_suffix(q)),
        }
    }

    /// The file of the result, under the name `study`.
    pub(super) fn form_file(&self, study: &str) -> Option<FileRequest> {
        let Some(Values::Form(v)) = self.solution.as_ref().map(|s| &s.values) else {
            return None;
        };
        let file = v.file.as_ref()?;
        Some(FileRequest::Export {
            name: study.to_owned(),
            extension: file.known()?,
            bytes: file.text.clone().into_bytes(),
        })
    }

    pub(super) fn form_chart(&self, key: &str) -> Chart {
        let own = self.tables.of_form.charts.iter().find(|c| c.0 == key);
        own.map(|c| c.1.clone()).unwrap_or_default()
    }

    /// Has the table in row `key` a row for each step?
    pub(super) fn is_of_steps(&self, key: &str) -> bool {
        let mut all = self.tables.of_form.tables.iter();
        all.any(|t| t.0.of_steps && t.0.name == key)
    }
}
