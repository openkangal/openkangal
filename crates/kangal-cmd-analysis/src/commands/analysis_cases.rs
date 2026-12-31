// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Case list the dialogs of an analysis share
//! (docs/design/analysis-document.md, "Commands"): the studies a command
//! can work on, one of them chosen. An analysis with one study has no
//! choice to make, so the row is left out. What makes a condition chooses no
//! other study by itself: when the current one cannot take it, the row is there
//! and waits for a click.

use crate::analysis::{ItemId, Study};
use crate::analysis_state::current;
use crate::command::{Cx, Field, FieldValue, ListRow};
pub(crate) use crate::table::text_row;

pub(crate) const KEY: &str = "f_ana_cases";

/// The studies a dialog offers.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Cases {
    list: Vec<(ItemId, String)>,
    chosen: Option<ItemId>,
    /// The study the window stands on.
    current: Option<ItemId>,
    /// The name of the current study when it takes none of what is made.
    refuses: Option<String>,
}

impl Cases {
    /// The studies `fits` takes; the current one is chosen when it is among
    /// them, else the first.
    pub(crate) fn of(cx: &Cx, fits: impl Fn(&Study) -> bool) -> Cases {
        let Some(a) = cx.doc.analysis() else {
            return Cases::default();
        };
        let current = current(a, &cx.analysis).map(|s| s.id);
        let mut out = Cases {
            chosen: current,
            current,
            ..Cases::default()
        };
        out.follow(cx, fits);
        out
    }

    /// The studies that take a condition. When the current one is not among
    /// them none is chosen: a condition never goes into another study unasked.
    pub(crate) fn taking(cx: &Cx, fits: impl Fn(&Study) -> bool) -> Cases {
        let mut out = Cases::of(cx, &fits);
        let study = cx.doc.analysis().and_then(|a| current(a, &cx.analysis));
        if let Some(study) = study.filter(|s| !fits(s)) {
            out.refuses = Some(study.name.clone());
            out.chosen = None;
        }
        out
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// The current study, when it cannot take what is made and no other one is
    /// chosen yet.
    pub(crate) fn refusing(&self) -> Option<&str> {
        self.refuses.as_deref().filter(|_| self.chosen.is_none())
    }

    /// Takes over the studies as they are now; a chosen one that is gone
    /// gives way to the first.
    pub(crate) fn follow(&mut self, cx: &Cx, fits: impl Fn(&Study) -> bool) {
        let Some(a) = cx.doc.analysis() else { return };
        self.list = (a.studies.iter().filter(|s| fits(s)))
            .map(|s| (s.id, s.name.clone()))
            .collect();
        if !self.list.iter().any(|s| Some(s.0) == self.chosen) {
            self.chosen = self.list.first().map(|s| s.0);
        }
    }

    pub(crate) fn chosen(&self) -> Option<ItemId> {
        self.chosen
    }

    pub(crate) fn choose(&mut self, id: ItemId) {
        self.chosen = Some(id);
    }

    pub(crate) fn push_field(&self, out: &mut Vec<Field>) {
        let elsewhere = self.list.first().is_some_and(|s| Some(s.0) != self.current);
        if self.list.len() > 1 || elsewhere {
            out.push(Field {
                key: KEY,
                value: FieldValue::List {
                    rows: self.list.len(),
                    selected: self.list.iter().position(|s| Some(s.0) == self.chosen),
                },
            });
        }
    }

    /// The row with all the studies first; `all`: they are chosen.
    pub(crate) fn push_all_field(&self, all: bool, out: &mut Vec<Field>) {
        let mut own = Vec::new();
        self.push_field(&mut own);
        if let Some(FieldValue::List { rows, selected }) = own.first_mut().map(|f| &mut f.value) {
            *rows += 1;
            *selected = if all {
                Some(0)
            } else {
                selected.map(|i| i + 1)
            };
        }
        out.append(&mut own);
    }

    pub(crate) fn rows(&self) -> Vec<ListRow> {
        self.list.iter().map(|s| text_row(s.1.clone())).collect()
    }

    pub(crate) fn select(&mut self, row: Option<usize>) {
        if let Some((id, _)) = row.and_then(|i| self.list.get(i)) {
            self.chosen = Some(*id);
        }
    }
}
