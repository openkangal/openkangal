// SPDX-License-Identifier: AGPL-3.0-or-later
//! The list of a described kind in its dialog, such as the joints of a
//! mechanism: one row with the lines, and below it what is asked for the
//! line chosen (docs/patterns/study-kinds.md, "Lists").

use super::{rows, said, set, window};
use crate::analysis::{EntrySettings, ListForm, Setting, Settings, StudyKind};
use crate::analysis_source::Source;
use crate::command::{Field, FieldValue};
use crate::i18n::{tr, Lang};
use crate::units::NumberFormat;

/// A line there is now.
pub(crate) struct Entry {
    /// Its name in files; it never changes.
    pub id: String,
    pub name: String,
    /// The settings it is asked for, by their names.
    pub asks: Vec<&'static str>,
}

struct Line {
    entry: Entry,
    settings: Settings,
}

/// The list as a dialog holds it; empty for a kind without one.
#[derive(Default)]
pub(crate) struct Entries {
    form: Option<&'static ListForm>,
    lines: Vec<Line>,
    /// What is kept of lines the document no longer has.
    gone: Vec<EntrySettings>,
    chosen: usize,
}

impl Entries {
    /// The lines `source` has for a study of `kind`, with the settings
    /// `kept`.
    pub(crate) fn of(kind: StudyKind, source: Option<&Source>, kept: &[EntrySettings]) -> Entries {
        let Some(study) = kind.form().map(|f| f.of) else {
            return Entries::default();
        };
        let (Some(form), Some(lines)) = (&study.list, window(study).entries) else {
            return Entries::default();
        };
        let line = |entry: Entry| Line {
            settings: form.settings_of(kept, &entry.id),
            entry,
        };
        let lines: Vec<Line> = source
            .map_or_else(Vec::new, lines)
            .into_iter()
            .map(line)
            .collect();
        let is_there = |e: &&EntrySettings| lines.iter().any(|l| l.entry.id == e.of);
        Entries {
            form: Some(form),
            gone: kept.iter().filter(|e| !is_there(e)).cloned().collect(),
            lines,
            chosen: 0,
        }
    }

    /// What a study keeps of it.
    pub(crate) fn kept(&self) -> Vec<EntrySettings> {
        let Some(form) = self.form else {
            return Vec::new();
        };
        let own = self.lines.iter();
        let own = own.filter_map(|l| form.kept(&l.entry.id, &l.settings));
        own.chain(self.gone.iter().cloned()).collect()
    }

    pub(crate) fn push_rows(&self, out: &mut Vec<Field>) {
        let (Some(form), Some(line)) = (self.form, self.lines.get(self.chosen)) else {
            return;
        };
        out.push(Field {
            key: form.key,
            value: FieldValue::List {
                rows: self.lines.len(),
                selected: Some(self.chosen),
            },
        });
        let own = rows(&line.settings).into_iter();
        out.extend(own.filter(|f| line.asks(form, f.key)));
    }

    /// The names of the lines; `None` when `key` is not its row.
    pub(crate) fn list(&self, key: &str) -> Option<Vec<String>> {
        self.form.filter(|f| f.key == key)?;
        Some(self.lines.iter().map(|l| l.entry.name.clone()).collect())
    }

    /// False when `key` is not its row.
    pub(crate) fn select(&mut self, key: &str, row: Option<usize>) -> bool {
        if self.form.is_none_or(|f| f.key != key) {
            return false;
        }
        if let Some(row) = row.filter(|r| *r < self.lines.len()) {
            self.chosen = row;
        }
        true
    }

    pub(crate) fn set(&mut self, key: &str, value: FieldValue) {
        if let Some(line) = self.lines.get_mut(self.chosen) {
            set(&mut line.settings, key, value);
        }
    }

    /// In words, a line each: what is asked for and not as usual.
    pub(crate) fn said(&self, f: &NumberFormat, lang: Lang) -> Vec<(String, String)> {
        let Some(form) = self.form else {
            return Vec::new();
        };
        let words = |l: &Line| {
            let kept = form.kept(&l.entry.id, &l.settings)?;
            let changed = |key: &str| {
                let own = form.settings.iter().find(|s| s.key == key);
                own.is_some_and(|s| kept.set.contains_key(s.id))
            };
            let all = said(&l.settings, f, lang).into_iter();
            let all = all.filter(|(key, _)| changed(key) && l.asks(form, key));
            let text: Vec<String> = all
                .map(|(key, value)| format!("{}: {value}", tr(lang, key)))
                .collect();
            Some((l.entry.name.clone(), text.join(", ")))
        };
        self.lines.iter().filter_map(words).collect()
    }
}

impl Line {
    /// Is it asked for the setting of row `key`?
    fn asks(&self, form: &ListForm, key: &str) -> bool {
        let own = |s: &&Setting| s.key == key;
        let setting = form.settings.iter().find(own);
        setting.is_some_and(|s| self.entry.asks.contains(&s.id))
    }
}
