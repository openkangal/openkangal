// SPDX-License-Identifier: AGPL-3.0-or-later
//! Change Main Body and Insert in New Body (docs/design/features.md §12):
//! one dialog with a box of the body, or of the features, filled from the
//! selection. A second click on a feature takes it out of the box.

use super::feature::{self, Outcome};
use crate::body::Failure;
use crate::command::{Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem};
use crate::doc::{Document, FeatureId};
use crate::i18n::Lang;

const NOTE: &str = "f_regroup_state";

/// What the dialog does with the picked objects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Regrouping {
    /// The picked body becomes the main body.
    MainBody,
    /// The picked features go into a new body, assembled in their place.
    NewBody,
}

impl Regrouping {
    fn key(self) -> &'static str {
        match self {
            Regrouping::MainBody => "f_main_body",
            Regrouping::NewBody => "f_new_body_features",
        }
    }

    /// Changes `doc`; the feature to select afterwards.
    fn apply(self, doc: &mut Document, picked: &[FeatureId]) -> Result<FeatureId, Failure> {
        match self {
            Regrouping::MainBody => {
                let &body = picked.first().ok_or("err_main_body_none")?;
                doc.set_main_body(body)?;
                Ok(body)
            }
            Regrouping::NewBody => doc.insert_in_new_body(picked).map(|(body, _)| body),
        }
    }
}

pub struct RegroupCommand {
    what: Regrouping,
    picked: Vec<FeatureId>,
    outcome: Outcome<()>,
}

impl RegroupCommand {
    /// The empty dialog; the session offers the selection to its box next.
    pub fn new(what: Regrouping) -> Self {
        RegroupCommand {
            what,
            picked: Vec::new(),
            outcome: Outcome::Missing(""),
        }
    }

    /// Takes `item`, or gives it back when it is held already.
    fn add(&mut self, cx: &Cx, item: &SelItem) {
        match self.what {
            Regrouping::MainBody => {
                if let Some(body) = cx.body_of_item(item) {
                    self.picked = vec![body];
                }
            }
            Regrouping::NewBody => {
                let (SelItem::Feature(id) | SelItem::Sub { feature: id, .. }) = item else {
                    return;
                };
                match self.picked.iter().position(|p| p == id) {
                    Some(at) => {
                        self.picked.remove(at);
                    }
                    None => self.picked.push(*id),
                }
            }
        }
    }

    fn compute(&self, cx: &Cx) -> Outcome<()> {
        if self.picked.is_empty() {
            return Outcome::Missing(match self.what {
                Regrouping::MainBody => "err_main_body_none",
                Regrouping::NewBody => "err_new_body_none",
            });
        }
        let mut trial = cx.doc.without_history();
        Outcome::of(self.what.apply(&mut trial, &self.picked).map(|_| ()))
    }
}

impl Command for RegroupCommand {
    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(self.outcome.ready().map(|_| ()))
    }

    fn id(&self) -> &'static str {
        match self.what {
            Regrouping::MainBody => "change_main_body",
            Regrouping::NewBody => "insert_in_new_body",
        }
    }

    fn prompt(&self) -> &'static str {
        match self.what {
            Regrouping::MainBody => "prompt_main_body",
            Regrouping::NewBody => "prompt_new_body",
        }
    }

    /// Any selected object stands for its body, which the box itself does not
    /// take.
    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if self.what == Regrouping::MainBody {
            let bodies = cx.selection.iter().filter_map(|i| cx.body_of_item(i));
            self.picked = bodies.last().into_iter().collect();
        }
        Ok(Flow::Continue)
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(match self.what {
                Regrouping::MainBody => SelFilter::BodyNode,
                Regrouping::NewBody => SelFilter::TreeNode,
            }),
            point: false,
            dialog: true,
        }
    }

    fn held(&self) -> Vec<SelItem> {
        self.picked.iter().map(|&id| SelItem::Feature(id)).collect()
    }

    fn fields(&self) -> Vec<Field> {
        let filled = match self.picked.as_slice() {
            [] => None,
            [one] => Some(Pick::Feature(*one)),
            many => Some(Pick::Several(many.len())),
        };
        let mut rows = vec![Field {
            key: self.what.key(),
            value: FieldValue::Slot {
                filled,
                active: true,
            },
        }];
        rows.extend(feature::note_row(NOTE, self.outcome.failure()));
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        feature::note_text(key, NOTE, self.outcome.failure(), lang)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.picked.retain(|&id| cx.doc.feature(id).is_some());
        self.outcome = self.compute(cx);
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if let (true, FieldValue::Slot { filled: None, .. }) = (key == self.what.key(), value) {
            self.picked.clear();
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        self.add(cx, item);
        Flow::Continue
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.outcome = self.compute(cx);
        self.outcome.ready()?;
        cx.doc.checkpoint();
        let select = self
            .what
            .apply(&mut cx.doc, &self.picked)
            .map_err(|e| e.key)?;
        cx.select_only(select);
        Ok(Flow::Finish)
    }
}
