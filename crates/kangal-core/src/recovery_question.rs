// SPDX-License-Identifier: AGPL-3.0-or-later
//! The question at start, "The last session ended unexpectedly"
//! (docs/design/recovery.md): which records it lists, which are checked and
//! what an answer does. It is kept with the records, so the window's dialog
//! and an agent answer the same question.

use crate::i18n::{tr, Lang};
use crate::journal::Step;
use crate::recovery::{DocKind, Keeper, Record};
use crate::workbench::WorkbenchId;
use crate::workspace::Workspace;

/// Commands named in a line about a record.
const NAMED: usize = 4;

/// A record the question lists, and whether it is checked.
#[derive(Clone, Debug)]
pub struct Asked {
    pub record: Record,
    pub checked: bool,
}

/// The buttons of the question.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// Opens the documents.
    Recover,
    /// Deletes the records.
    Discard,
    /// Keeps the records; those that can be opened are asked about again at
    /// the next start.
    Later,
}

impl Answer {
    pub const ALL: [Answer; 3] = [Answer::Recover, Answer::Discard, Answer::Later];

    /// The name an agent gives.
    pub fn key(self) -> &'static str {
        match self {
            Answer::Recover => "recover",
            Answer::Discard => "discard",
            Answer::Later => "later",
        }
    }

    /// The text id of its button.
    pub fn label(self) -> &'static str {
        match self {
            Answer::Recover => "recovery_recover",
            Answer::Discard => "recovery_discard",
            Answer::Later => "recovery_later",
        }
    }
}

/// What an answer did.
#[derive(Clone, Debug, Default)]
pub struct Answered {
    /// The names of the documents opened.
    pub recovered: Vec<String>,
    /// The names of the records deleted.
    pub discarded: Vec<String>,
    /// What did not work, or only in part.
    pub problems: Vec<String>,
}

impl Answered {
    /// The line for the status bar and whether all went well; `None` when
    /// there is nothing to say.
    pub fn message(&self, lang: Lang) -> Option<(String, bool)> {
        if let Some(problem) = self.problems.first() {
            return Some((problem.clone(), false));
        }
        let n = self.recovered.len();
        (n > 0).then(|| {
            (
                tr(lang, "recovery_done").replace("{}", &n.to_string()),
                true,
            )
        })
    }
}

impl Keeper {
    /// Opens the question when an earlier run left records, all checked, or
    /// records nobody can open that were not named in an answered question.
    pub fn ask(&mut self) {
        let asked: Vec<Asked> = self
            .pending()
            .into_iter()
            .map(|record| Asked {
                record,
                checked: true,
            })
            .collect();
        self.damaged = self.unreadable();
        let any = !asked.is_empty() || self.any_unseen();
        self.question = any.then_some(asked);
    }

    /// The open question's records; `None` when none is open.
    pub fn question(&self) -> Option<&[Asked]> {
        self.question.as_deref()
    }

    /// Checks or unchecks a record of the question.
    pub fn check(&mut self, key: &str, on: bool) {
        for asked in self.question.iter_mut().flatten() {
            if asked.record.key == key {
                asked.checked = on;
            }
        }
    }

    /// Record `key` is decided: it leaves the question, which closes with its
    /// last record.
    pub(crate) fn decided(&mut self, key: &str) {
        if let Some(asked) = &mut self.question {
            asked.retain(|a| a.record.key != key);
        }
        self.close_when_empty();
    }

    /// The question has nothing left to ask.
    pub(crate) fn close_when_empty(&mut self) {
        if self.damaged.is_empty() && self.question.as_ref().is_some_and(Vec::is_empty) {
            self.question = None;
        }
    }

    /// Answers the open question for the records `keys`, or for the checked
    /// ones, and closes it: the others stay for the next start. Err: no
    /// question is open, or it does not list a key; nothing is done then.
    pub fn answer(
        &mut self,
        ws: &mut Workspace,
        answer: Answer,
        keys: Option<&[String]>,
    ) -> Result<Answered, String> {
        let asked = self
            .question
            .as_ref()
            .ok_or("no recovery question is open")?;
        if let Some(unknown) = keys
            .into_iter()
            .flatten()
            .find(|k| !asked.iter().any(|a| a.record.key == **k))
        {
            return Err(format!("the recovery question does not list {unknown}"));
        }
        let chosen: Vec<(String, String)> = asked
            .iter()
            .filter(|a| keys.map_or(a.checked, |k| k.contains(&a.record.key)))
            .map(|a| (a.record.key.clone(), a.record.name.clone()))
            .collect();
        self.question = None;
        self.note_seen();
        let mut done = Answered::default();
        for (key, name) in chosen {
            match answer {
                Answer::Later => {}
                Answer::Discard => {
                    if self.discard(&key) {
                        done.discarded.push(name);
                    }
                }
                Answer::Recover => match self.recover(ws, &key) {
                    Ok(restored) => {
                        done.problems.extend(restored.stopped_text(&name, ws.lang));
                        done.recovered.push(name);
                    }
                    Err(reason) => done.problems.push(
                        tr(ws.lang, "recovery_failed")
                            .replace("{name}", &name)
                            .replace("{reason}", &reason),
                    ),
                },
            }
        }
        Ok(done)
    }
}

impl DocKind {
    /// The text id of its name.
    pub fn label(self) -> &'static str {
        match self {
            DocKind::Part => "recovery_kind_part",
            DocKind::Product => "recovery_kind_product",
            DocKind::Drawing => "recovery_kind_drawing",
            DocKind::Analysis => "recovery_kind_analysis",
            DocKind::Graph => "recovery_kind_graph",
        }
    }
}

/// How long ago `at` was, in words.
pub(crate) fn since(at: Option<u64>, lang: Lang) -> String {
    match (at, crate::platform::now_secs()) {
        (Some(at), Some(now)) => age_text(at, now, lang),
        (Some(at), None) => crate::platform::rfc3339(at),
        (None, _) => tr(lang, "recovery_unknown_time").to_owned(),
    }
}

impl Record {
    /// How long ago the document last changed.
    pub fn changed_text(&self, lang: Lang) -> String {
        since(self.last_at, lang)
    }

    /// What is unsaved in it: so many steps, or, of a record that holds the
    /// document as it is now, the whole of it.
    pub fn unsaved_text(&self, lang: Lang) -> String {
        match self.steps.len() {
            0 => tr(lang, "recovery_whole").to_owned(),
            1 => tr(lang, "recovery_one_step").to_owned(),
            n => tr(lang, "recovery_steps").replace("{}", &n.to_string()),
        }
    }

    /// Where the document is stored, or that it never was, and what else is
    /// to say of the record: what was done, a damaged end.
    pub fn notes_text(&self, lang: Lang) -> String {
        let place = self.location.clone();
        let place = place.unwrap_or_else(|| tr(lang, "recovery_new_part").to_owned());
        let end = self
            .damaged
            .then(|| tr(lang, "recovery_damaged").to_owned());
        let parts = [Some(place), Some(self.contents_text(lang)), end];
        let parts = parts.into_iter().flatten().filter(|p| !p.is_empty());
        parts.collect::<Vec<_>>().join("  -  ")
    }

    /// What was done in it, the most used commands first ("Pad x3, Edge
    /// Fillet"): it tells apart documents that all have the name of a new
    /// part. Empty without such steps.
    pub fn contents_text(&self, lang: Lang) -> String {
        let mut used: Vec<(&str, usize)> = Vec::new();
        for step in &self.steps {
            let Step::Run { command, .. } = step else {
                continue;
            };
            let builds = crate::registry::registry()
                .command(command)
                .is_some_and(|c| {
                    (c.create.is_some() || c.described.is_some())
                        && c.workbench != Some(WorkbenchId::Sketcher)
                });
            if !builds {
                continue;
            }
            match used.iter_mut().find(|u| u.0 == command) {
                Some(u) => u.1 += 1,
                None => used.push((command, 1)),
            }
        }
        used.sort_by_key(|u| std::cmp::Reverse(u.1));
        let more = used.len() > NAMED;
        let mut names: Vec<String> = used
            .iter()
            .take(NAMED)
            .map(|&(id, n)| match n {
                1 => tr(lang, id).to_owned(),
                n => format!("{} x{n}", tr(lang, id)),
            })
            .collect();
        if more {
            names.push("...".into());
        }
        names.join(", ")
    }
}

/// How long before `now` the time `at` was (both seconds since 1970), in the
/// largest whole unit.
#[doc(hidden)]
pub fn age_text(at: u64, now: u64, lang: Lang) -> String {
    let minutes = now.saturating_sub(at) / 60;
    let (key, n) = match minutes {
        0 => return tr(lang, "recovery_just_now").to_owned(),
        1..=59 => ("recovery_minutes_ago", minutes),
        60..=1439 => ("recovery_hours_ago", minutes / 60),
        _ => ("recovery_days_ago", minutes / 1440),
    };
    tr(lang, key).replace("{}", &n.to_string())
}
