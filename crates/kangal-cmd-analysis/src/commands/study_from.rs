// SPDX-License-Identifier: AGPL-3.0-or-later
//! Study from This Result (docs/design/study-kinds.md, "Feeds"): a list of
//! the kinds of study that can take a result of the current one; OK opens
//! the dialog of the chosen kind with the link already made.

use super::analysis_cases::{text_row, Cases, KEY as CASES};
use crate::analysis::{Feed, ItemId, Study, StudyKind};
use crate::command::{Command, Cx, Field, FieldValue, Flow, ListRow, Request};
use crate::i18n::{tr, Lang};

const INTO: &str = "f_ana_study_from";

/// The kinds that can take a result, and which.
fn takers(from: &Study) -> Vec<(StudyKind, &'static Feed)> {
    let of = |kind: StudyKind| {
        let mut feeds = kind.about().feeds.iter();
        // On the mesh of `from`, as the new one will be.
        let feed = feeds.find(|f| f.fits(from, from.mesh))?;
        Some((kind, feed))
    };
    StudyKind::all_new().filter_map(of).collect()
}

/// Can another study take a result of `study`?
pub(crate) fn can_feed(study: &Study) -> bool {
    !takers(study).is_empty()
}

#[derive(Default)]
pub struct StudyFrom {
    cases: Cases,
    /// The kinds, and the words of each.
    into: Vec<(StudyKind, &'static Feed, String)>,
    chosen: usize,
}

impl StudyFrom {
    fn read(&mut self, cx: &Cx) {
        let lang = cx.options.language;
        let from = cx.doc.analysis().and_then(|a| {
            let id = self.cases.chosen()?;
            a.study(id)
        });
        let text = |kind: StudyKind, feed: &Feed| {
            let [kind, what] = [kind.command(), feed.name].map(|k| tr(lang, k));
            format!("{kind} ({what})")
        };
        let all = from.map_or_else(Vec::new, takers).into_iter();
        self.into = all.map(|(k, f)| (k, f, text(k, f))).collect();
        self.chosen = 0;
    }

    fn from(&self) -> Option<ItemId> {
        self.cases.chosen()
    }
}

impl Command for StudyFrom {
    fn id(&self) -> &'static str {
        "ana_study_from"
    }

    fn prompt(&self) -> &'static str {
        "prompt_ana_study_from"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        cx.doc.analysis().ok_or("err_ana_only")?;
        self.cases = Cases::of(cx, can_feed);
        if self.cases.chosen().is_none() {
            return Err("err_ana_feeds_nothing");
        }
        self.read(cx);
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = Vec::new();
        self.cases.push_field(&mut out);
        out.push(Field {
            key: INTO,
            value: FieldValue::List {
                rows: self.into.len(),
                selected: Some(self.chosen),
            },
        });
        out
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        match key {
            CASES => self.cases.rows(),
            _ => self.into.iter().map(|i| text_row(i.2.clone())).collect(),
        }
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        match (key, row) {
            (CASES, _) => {
                self.cases.select(row);
                self.read(cx);
            }
            (INTO, Some(row)) if row < self.into.len() => self.chosen = row,
            _ => {}
        }
    }

    fn text(&self, _key: &str, _lang: Lang) -> String {
        String::new()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let (kind, feed, _) = self.into.get(self.chosen).ok_or("err_ana_feeds_nothing")?;
        cx.analysis.current = self.from();
        cx.analysis.take = self.from().map(|id| (id, feed.what));
        cx.follow_up = Some(kind.command());
        Ok(Flow::Finish)
    }
}
