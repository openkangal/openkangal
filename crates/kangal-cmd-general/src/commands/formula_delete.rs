// SPDX-License-Identifier: AGPL-3.0-or-later
//! The question of the Formula dialog before a parameter that others read is
//! deleted (docs/design/values.md): who reads it, and whether they keep the
//! value it has now or go with it.

use super::FormulaCommand;
use crate::command::{Cx, Field, FieldValue, ListRow};
use crate::params::readers::Readers;
use crate::params::{ParamId, ParamRef};

const READERS: &str = "f_fx_readers";
const HOW: &str = "f_fx_readers_how";
const NOW: &str = "f_fx_delete_now";
const KEEP: &str = "f_fx_keep";

/// In the order of the choice.
const WAYS: &[&str] = &["fx_readers_value", "fx_readers_delete"];

/// The question as it stands.
pub(super) struct Question {
    id: ParamId,
    /// The formulas, rules and checks that read it, as the list shows them.
    readers: Vec<String>,
    how: Readers,
}

impl Question {
    pub(super) fn rows(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        vec![
            row(
                READERS,
                FieldValue::List {
                    rows: self.readers.len(),
                    selected: None,
                },
            ),
            row(
                HOW,
                FieldValue::Choice {
                    options: WAYS,
                    selected: usize::from(self.how == Readers::Delete),
                },
            ),
            row(NOW, FieldValue::Button { enabled: true }),
            row(KEEP, FieldValue::Button { enabled: true }),
        ]
    }

    pub(super) fn list(&self, key: &str) -> Option<Vec<ListRow>> {
        let row = |text: &String| ListRow {
            key: "",
            items: Vec::new(),
            text: Some(text.clone()),
        };
        (key == READERS).then(|| self.readers.iter().map(row).collect())
    }

    pub(super) fn set(&mut self, key: &str, chosen: usize) {
        if key == HOW {
            self.how = match chosen {
                0 => Readers::KeepValue,
                _ => Readers::Delete,
            };
        }
    }
}

/// What reads `id`, one text each; the last one says how many more follow
/// those.
fn readers(cx: &Cx, id: ParamId) -> Vec<String> {
    let r = ParamRef::User(id);
    let read = cx.doc.readers_shown(&r).into_iter().map(|x| x.text);
    let mut out: Vec<String> = read.collect();
    let more = cx.doc.behind_readers(&r);
    if !out.is_empty() && more > 0 {
        let text = crate::i18n::tr(crate::i18n::Lang::En, "fx_readers_behind");
        out.push(text.replacen("{}", &more.to_string(), 1));
    }
    out
}

impl FormulaCommand {
    /// Deletes the selected user parameter, or asks first when others read it.
    pub(super) fn delete_selected(&mut self, cx: &mut Cx) {
        let Some(ParamRef::User(id)) = self.selected.clone() else {
            return;
        };
        let readers = readers(cx, id);
        if !readers.is_empty() {
            self.question = Some(Question {
                id,
                readers,
                how: Readers::default(),
            });
            return;
        }
        self.delete(cx, id, Readers::default());
    }

    fn delete(&mut self, cx: &mut Cx, id: ParamId, how: Readers) {
        self.question = None;
        self.change(cx, |doc| doc.delete_param_as(id, how));
        if self.message.is_none() {
            self.selected = None;
        }
    }

    /// A button of the question; false: it is none of them.
    pub(super) fn answer(&mut self, cx: &mut Cx, key: &str) -> bool {
        let Some(q) = &self.question else {
            return false;
        };
        match key {
            NOW => {
                let (id, how) = (q.id, q.how);
                self.delete(cx, id, how);
            }
            KEEP => self.question = None,
            _ => return false,
        }
        true
    }

    /// The question is about the selected parameter and shows who reads it
    /// now.
    pub(super) fn sync_question(&mut self, cx: &Cx) {
        let Some(q) = &mut self.question else {
            return;
        };
        q.readers = readers(cx, q.id);
        let is_selected = self.selected == Some(ParamRef::User(q.id));
        if q.readers.is_empty() || !is_selected {
            self.question = None;
        }
    }
}
