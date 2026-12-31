// SPDX-License-Identifier: AGPL-3.0-or-later
//! Explode: a pattern becomes features of their own
//! (docs/design/features.md §13). One box for the pattern, filled from the
//! selection.

use super::feature::{self, Outcome};
use crate::body::Failure;
use crate::command::{Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem};
use crate::doc::{Document, FeatureId};
use crate::i18n::Lang;

const PATTERN: &str = "f_explode_pattern";
const NOTE: &str = "f_explode_state";

pub struct ExplodePatternCommand {
    pattern: Option<FeatureId>,
    outcome: Outcome<()>,
    /// Why OK refused, until the pattern changes: found by an update of the
    /// changed part, which is not made while the dialog only waits.
    refused: Option<Failure>,
}

impl ExplodePatternCommand {
    /// The dialog filled from the selection.
    pub fn new(cx: &Cx) -> Self {
        let mut cmd = ExplodePatternCommand {
            pattern: None,
            outcome: Outcome::Missing(""),
            refused: None,
        };
        if let Some(item) = cx.selection.first() {
            cmd.take(item);
        }
        cmd
    }

    fn take(&mut self, item: &SelItem) {
        if let SelItem::Feature(id) | SelItem::Sub { feature: id, .. } = item {
            self.pattern = Some(*id);
            self.refused = None;
        }
    }

    /// The part with the pattern exploded.
    fn changed(&self, cx: &Cx) -> Outcome<(Document, Vec<FeatureId>)> {
        let Some(id) = self.pattern else {
            return Outcome::Missing("err_explode_none");
        };
        let mut trial = cx.doc.without_history();
        let made = trial.explode_pattern(&cx.build, id);
        Outcome::of(made.map(|made| (trial, made)))
    }

    fn failure(&self) -> Option<&Failure> {
        self.refused.as_ref().or_else(|| self.outcome.failure())
    }
}

impl Command for ExplodePatternCommand {
    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        if let Some(refused) = &self.refused {
            return Some(Err(refused.key));
        }
        Some(self.outcome.ready().map(|_| ()))
    }

    fn id(&self) -> &'static str {
        "explode_pattern"
    }

    fn prompt(&self) -> &'static str {
        "prompt_explode_pattern"
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::TreeNode),
            point: false,
            dialog: true,
        }
    }

    fn held(&self) -> Vec<SelItem> {
        self.pattern.map(SelItem::Feature).into_iter().collect()
    }

    fn fields(&self) -> Vec<Field> {
        let mut rows = vec![Field {
            key: PATTERN,
            value: FieldValue::Slot {
                filled: self.pattern.map(Pick::Feature),
                active: true,
            },
        }];
        rows.extend(feature::note_row(NOTE, self.failure()));
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        feature::note_text(key, NOTE, self.failure(), lang)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.pattern = self.pattern.filter(|&id| cx.doc.feature(id).is_some());
        self.outcome = self.changed(cx).map(|_| ());
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if let (PATTERN, FieldValue::Slot { filled: None, .. }) = (key, value) {
            self.pattern = None;
            self.refused = None;
        }
    }

    fn pick(&mut self, _cx: &mut Cx, item: &SelItem) -> Flow {
        self.take(item);
        Flow::Continue
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let pattern = self.pattern.ok_or("err_explode_none")?;
        let changed = self.changed(cx);
        let (after, made) = changed.ready()?;
        if let Err(failure) = cx.doc.explode_check(&cx.build, pattern, after) {
            let key = failure.key;
            self.refused = Some(failure);
            return Err(key);
        }
        cx.doc.checkpoint();
        cx.doc.state = after.state.clone();
        if let Some(&last) = made.last() {
            cx.select_only(last);
        }
        Ok(Flow::Finish)
    }
}
