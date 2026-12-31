// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fills the list of messages (docs/design/messages.md). A front end calls
//! [`Workspace::follow_messages`] when an event has ended; what the sessions tell then
//! is compared with what they told before.
//!
//! Decision: the list looks at the places by which a message reaches the person, and
//! the hundreds of places that make one know nothing of it. So nothing can be
//! forgotten, and what flickers while a value is typed or dragged is never seen.

use super::{DocumentId, Workspace};
use crate::doc::FeatureId;
use crate::i18n::tr;
use crate::messages::{Kind, Messages, Source};
use crate::runs::State as RunState;
use crate::session::Session;
use std::collections::{BTreeSet, HashMap};

/// With more new failures than this one message names their number: the first ones
/// make the others, and Update Diagnosis lists them all.
const EACH: usize = 3;

#[derive(Default)]
pub(super) struct State {
    list: Messages,
    /// By document; none: no document is open.
    seen: HashMap<Option<DocumentId>, Seen>,
    /// How many notices had been given.
    notices: u64,
    /// The computations whose end was told.
    ended: BTreeSet<u64>,
    display: Option<&'static str>,
    /// What the last macro or the front end said; one line for all documents.
    script: Option<(String, bool)>,
}

/// What a document told when it was looked at last.
#[derive(Clone, Default)]
struct Seen {
    said: (u64, Option<String>),
    note: (u64, Option<&'static str>),
    error: (u64, Option<&'static str>),
    /// The state of the model the lists below are of.
    generation: Option<u64>,
    failed: Vec<FeatureId>,
    warned: Vec<FeatureId>,
}

struct Found {
    kind: Kind,
    text: String,
    source: Source,
    seen: bool,
}

/// Is `now` something, and another than `before`?
fn is_new<T: PartialEq>(before: &(u64, Option<T>), now: &(u64, Option<T>)) -> bool {
    now.1.is_some() && before != now
}

fn source(s: &Session, document: Option<DocumentId>) -> Source {
    Source {
        document,
        name: document.map_or_else(String::new, |_| s.cx.doc.state.name.clone()),
        command: s.active_id(),
        item: None,
    }
}

impl Workspace {
    /// The messages of this run.
    pub fn messages(&self) -> &Messages {
        &self.messages.list
    }

    /// For the person at the window, who alone reads, removes and clears them.
    pub fn messages_mut(&mut self) -> &mut Messages {
        &mut self.messages.list
    }

    /// Takes up what was told since the last call. Not while something is dragged or
    /// typed: only what stands when that ends is a message.
    pub fn follow_messages(&mut self) {
        let mut state = std::mem::take(&mut self.messages);
        let mut found = Vec::new();
        self.look_at_notices(&mut state, &mut found);
        self.look_at_status(&mut state, &mut found);
        self.look_at_runs(&mut state, &mut found);
        let is_open = |d: &DocumentId| self.index(*d).is_some();
        state.seen.retain(|d, _| d.as_ref().is_none_or(is_open));
        let at = crate::platform::now_secs();
        for f in found {
            state.list.add(f.kind, &f.text, f.source, at, f.seen);
        }
        self.messages = state;
    }

    /// Notices of any document: files, imports, refusals.
    fn look_at_notices(&self, state: &mut State, found: &mut Vec<Found>) {
        // Counted before the notices are read: one given meanwhile is not lost.
        let given = Session::notices_given();
        let own = self.docs.iter().map(|e| (Some(e.id), &e.session));
        for (id, s) in own.chain([(None, &self.blank)]) {
            if !s.notice_given_after(state.notices) {
                continue;
            }
            let kind = match s.notice_refuses() {
                true => Kind::Error,
                false => Kind::News,
            };
            found.extend(s.notice_text().map(|text| Found {
                kind,
                text,
                source: source(s, id),
                seen: false,
            }));
        }
        state.notices = given;
    }

    /// What the active document tells in the status bar, in its dialog and in the tree.
    fn look_at_status(&self, state: &mut State, found: &mut Vec<Found>) {
        let s = self.holder();
        let id = self.active_document();
        let is_first = !state.seen.contains_key(&id);
        let before = state.seen.entry(id).or_default();
        let mut add = |kind: Kind, text: String, item: Option<FeatureId>, seen: bool| {
            let source = Source {
                item,
                ..source(s, id)
            };
            found.push(Found {
                kind,
                text,
                source,
                seen,
            });
        };
        if s.active_id().is_none() && s.cx.active_sketch.is_none() {
            before.look_at_features(s, is_first, &mut add);
        }
        let (commands, refusals) = s.rounds;
        let said = (commands, s.status_text.clone());
        if is_new(&before.said, &said) && !s.tells_a_warning() {
            // The status bar holds a note until the next command: it need not come a
            // second time.
            let text = said.1.clone().unwrap_or_default();
            match s.tells_a_refusal() {
                true => add(Kind::Error, text, None, false),
                false => add(Kind::News, text, None, true),
            }
        }
        before.said = said;
        let note = (commands, s.status_note);
        if let (true, Some(key)) = (is_new(&before.note, &note), note.1) {
            add(Kind::Warning, tr(s.lang, key).to_owned(), None, false);
        }
        before.note = note;
        let error = (refusals, s.error);
        if let (true, Some(key)) = (is_new(&before.error, &error), error.1) {
            // An open dialog shows it above its buttons.
            let shown = s.dialog().is_some();
            add(Kind::Error, tr(s.lang, key).to_owned(), None, shown);
        }
        before.error = error;
        let script = s.macro_message();
        if script != state.script {
            match script.clone() {
                Some((text, true)) => add(Kind::Done, text, None, true),
                Some((text, false)) => add(Kind::Error, text, None, false),
                None => {}
            }
        }
        state.script = script;
        if s.display_note != state.display {
            if let Some(key) = s.display_note {
                add(Kind::Warning, tr(s.lang, key).to_owned(), None, false);
            }
        }
        state.display = s.display_note;
    }

    /// Computations of the list that ended or were stopped.
    fn look_at_runs(&self, state: &mut State, found: &mut Vec<Found>) {
        let lang = self.holder().lang;
        let list = self.blank.cx.runs.list();
        let there: BTreeSet<u64> = list.runs.iter().map(|r| r.id).collect();
        state.ended.retain(|id| there.contains(id));
        for run in &list.runs {
            let kind = match &run.state {
                RunState::Waiting | RunState::Running => {
                    // Computed once more: its next end is told again.
                    state.ended.remove(&run.id);
                    continue;
                }
                RunState::Done => Kind::Done,
                RunState::Failed(_) => Kind::Error,
                RunState::Stopped => Kind::News,
            };
            if !state.ended.insert(run.id) {
                continue;
            }
            let document = self.index_permanent(&run.document);
            found.push(Found {
                kind,
                text: format!("{}: {}", run.name, run.text(lang)),
                source: Source {
                    document: document.map(|i| self.docs[i].id),
                    name: run.of.clone(),
                    command: None,
                    item: Some(FeatureId(run.subject())),
                },
                // Who stopped it knows.
                seen: run.state == RunState::Stopped,
            });
        }
    }

    /// Can the window go to what message `number` is about? Not while a command
    /// runs there: it would take the click for itself.
    pub fn can_go_to_message(&self, number: u64) -> bool {
        self.place_told(number).is_some()
    }

    fn place_told(&self, number: u64) -> Option<(DocumentId, Option<FeatureId>)> {
        let source = &self.messages.list.get(number)?.source;
        let document = source.document?;
        let is_free = self.document(document)?.active_id().is_none();
        is_free.then_some((document, source.item))
    }

    /// Shows the document of message `number` with its feature or study selected.
    pub fn go_to_message(&mut self, number: u64) -> bool {
        let Some((document, item)) = self.place_told(number) else {
            return false;
        };
        self.activate_document(document);
        if let Some(item) = item {
            self.click(item, false);
            if self.enabled("reframe_on") {
                self.run("reframe_on");
            }
        }
        true
    }
}

impl Seen {
    /// The features that failed, or were made with a warning, since the last look.
    /// Warnings of a document just opened are only taken note of
    /// (session/warnings.rs has the same rule).
    fn look_at_features(
        &mut self,
        s: &Session,
        is_first: bool,
        add: &mut dyn FnMut(Kind, String, Option<FeatureId>, bool),
    ) {
        if self.generation.replace(s.generation) == Some(s.generation) {
            return;
        }
        let failed = s.failed_features();
        let warned = s.warned_features();
        let new = |now: &[FeatureId], before: &[FeatureId]| -> Vec<FeatureId> {
            let new = now.iter().filter(|id| !before.contains(id));
            new.copied().collect()
        };
        let mut kinds = vec![(Kind::Error, new(&failed, &self.failed), "msg_failed_many")];
        if !is_first {
            let new = new(&warned, &self.warned);
            kinds.push((Kind::Warning, new, "msg_warned_many"));
        }
        for (kind, new, many) in kinds {
            if new.len() > EACH {
                let text = tr(s.lang, many).replacen("{}", &new.len().to_string(), 1);
                add(kind, text, None, false);
                continue;
            }
            for row in new.into_iter().filter_map(|id| s.diagnosis_row(id)) {
                let text = format!("{}: {}", row.name, row.reason);
                add(kind, text, Some(row.feature), false);
            }
        }
        self.failed = failed;
        self.warned = warned;
    }
}
