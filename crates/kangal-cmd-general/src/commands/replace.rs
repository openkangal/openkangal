// SPDX-License-Identifier: AGPL-3.0-or-later
//! Replace (docs/design/features.md §15): the dialog that puts another
//! element in the place of one. Two boxes, the element to replace (filled
//! from the selection) and the new one, and the list of the features that
//! will refer to it.

use super::feature::{self, Outcome};
use crate::command::{
    Command, Cx, Field, FieldValue, Flow, ListRow, Pick, Request, SelFilter, SelItem,
};
use crate::doc::{FeatureId, Reference};
use crate::i18n::Lang;
use crate::transformation::{pick_of, reference_of};

const OLD: &str = "f_replace_old";
const NEW: &str = "f_replace_new";
const USERS: &str = "f_replace_users";
const DELETE: &str = "f_replace_delete";
const NOTE: &str = "f_replace_state";

pub struct Replace {
    old: Option<Reference>,
    new: Option<Reference>,
    /// The next pick goes to the second box.
    picks_new: bool,
    delete: bool,
    filled: [Option<Pick>; 2],
    /// The features that refer to the new element afterwards.
    outcome: Outcome<Vec<FeatureId>>,
}

impl Replace {
    /// The empty dialog; the session offers the selection to its boxes next,
    /// so a selected element is the one to replace.
    pub fn new() -> Self {
        Replace {
            picks_new: false,
            old: None,
            new: None,
            delete: false,
            filled: [None, None],
            outcome: Outcome::Missing("err_replace_no_old"),
        }
    }

    fn compute(&self, cx: &Cx) -> Outcome<Vec<FeatureId>> {
        let Some(old) = &self.old else {
            return Outcome::Missing("err_replace_no_old");
        };
        let Some(new) = &self.new else {
            return Outcome::Missing("err_replace_no_new");
        };
        let mut trial = cx.doc.without_history();
        Outcome::of(
            trial
                .replace_element(old, new, false)
                .and_then(|()| cx.doc.replace_users(old, new)),
        )
    }

    /// Only a whole feature can be deleted, not a face of one.
    fn can_delete(&self, cx: &Cx) -> bool {
        matches!(self.old, Some(Reference::Plane(id)) if cx.doc.deletable(id))
    }
}

impl Command for Replace {
    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(self.outcome.ready().map(|_| ()))
    }

    fn id(&self) -> &'static str {
        "replace"
    }

    fn prompt(&self) -> &'static str {
        if self.picks_new {
            "prompt_replace_new"
        } else {
            "prompt_replace_old"
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::Wireframe),
            point: false,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        let slot = |at: usize| FieldValue::Slot {
            filled: self.filled[at],
            active: self.picks_new == (at == 1),
        };
        let mut rows = vec![
            Field {
                key: OLD,
                value: slot(0),
            },
            Field {
                key: NEW,
                value: slot(1),
            },
        ];
        if matches!(self.old, Some(Reference::Plane(_))) {
            rows.push(Field {
                key: DELETE,
                value: FieldValue::Bool(self.delete),
            });
        }
        if let Some(users) = self.outcome.made() {
            rows.push(Field {
                key: USERS,
                value: FieldValue::List {
                    rows: users.len(),
                    selected: None,
                },
            });
        }
        rows.extend(feature::note_row(NOTE, self.outcome.failure()));
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        feature::note_text(key, NOTE, self.outcome.failure(), lang)
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        let users = self.outcome.made().filter(|_| key == USERS);
        let row = |id: &FeatureId| ListRow {
            key: "tree_child",
            items: vec![Pick::Feature(*id)],
            text: None,
        };
        users.map_or(Vec::new(), |users| users.iter().map(row).collect())
    }

    fn sync(&mut self, cx: &mut Cx) {
        for r in [&mut self.old, &mut self.new] {
            let gone = |r: &Reference| r.features().iter().any(|&f| cx.doc.feature(f).is_none());
            if r.as_ref().is_some_and(gone) {
                *r = None;
            }
        }
        self.filled = [&self.old, &self.new].map(|r| r.as_ref().map(|r| pick_of(cx, r)));
        self.delete &= self.can_delete(cx);
        self.outcome = self.compute(cx);
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            (DELETE, FieldValue::Bool(on)) => self.delete = on,
            (OLD | NEW, FieldValue::Slot { filled, active }) => {
                let held = if key == NEW {
                    &mut self.new
                } else {
                    &mut self.old
                };
                if filled.is_none() {
                    *held = None;
                }
                if active {
                    self.picks_new = key == NEW;
                }
            }
            _ => {}
        }
    }

    fn pick(&mut self, _cx: &mut Cx, item: &SelItem) -> Flow {
        if let Some(r) = reference_of(item) {
            if self.picks_new {
                self.new = Some(r);
            } else {
                self.old = Some(r);
                self.picks_new = true;
            }
        }
        Flow::Continue
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.outcome = self.compute(cx);
        self.outcome.ready()?;
        let (Some(old), Some(new)) = (&self.old, &self.new) else {
            return Err("err_replace_no_new");
        };
        cx.doc.checkpoint();
        cx.doc
            .replace_element(old, new, self.delete)
            .map_err(|e| e.key)?;
        cx.selection.clear();
        Ok(Flow::Finish)
    }
}
