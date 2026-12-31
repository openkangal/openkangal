// SPDX-License-Identifier: AGPL-3.0-or-later
//! One document in two places (docs/design/large-products.md, "One file, one
//! document"). A file copied outside the program keeps its permanent id, so
//! the id does not tell a copy from the same file under another name, and
//! two documents under one id must never be open: a product could not say
//! which one it shows.
//!
//! - The same state in both places: one document. After it was saved the
//!   other place is read again: changed with it, it is the same file;
//!   unchanged, it is a copy, and it is told that this one is older now.
//! - Different states: the person says which one counts.

use super::disk::file_mark;
use super::{Changed, DocumentId, Workspace};
use crate::command::FileRequest;
use crate::doc::Document;
use crate::file_version::other_version;
use crate::i18n::tr;
use crate::linked_files::on_another_server;
use crate::product;
use crate::session::{Answer, Session};
use std::collections::VecDeque;

/// The pending question of [`Session::confirm`]: which of two states?
pub(crate) const QUESTION: &str = "two_states";

/// The answers it takes, with the text ids of their buttons.
pub(crate) const ANSWERS: &[(Answer, &str)] = &[
    (Answer::Theirs, "two_states_theirs"),
    (Answer::OtherName, "two_states_new"),
    (Answer::Cancel, "two_states_keep"),
];

/// Another place in which the state of an open document was found.
struct Twin {
    document: DocumentId,
    location: String,
    /// What the file held then.
    mark: u64,
}

#[derive(Default)]
pub(super) struct State {
    twins: Vec<Twin>,
    /// Places to read again: a document was saved.
    look: VecDeque<String>,
}

/// What a text is to the open documents by its permanent id.
enum Known {
    /// No open document has it.
    New,
    /// This one is in the same state.
    Same(DocumentId),
    /// This one is in another.
    Other(DocumentId),
}

impl Session {
    /// The question's title and text.
    pub(crate) fn two_states_question(&self) -> (&'static str, String) {
        let say = |key: &'static str| tr(self.lang, key);
        let unknown = || say("two_states_no_time").to_owned();
        let other = self.changed_file.as_ref();
        let file = other
            .and_then(|o| std::str::from_utf8(&o.bytes).ok())
            .and_then(|t| Document::read(t).ok());
        let theirs = file.and_then(|d| d.meta.modified).unwrap_or_else(unknown);
        let own = self.cx.doc.meta.modified.clone().unwrap_or_else(unknown);
        let here = self.location.clone();
        let text = say("two_states_ask")
            .replacen("{}", &self.cx.doc.state.name, 1)
            .replacen(
                "{}",
                here.as_deref().unwrap_or(say("two_states_no_file")),
                1,
            )
            .replacen("{}", &own, 1)
            .replacen("{}", other.map_or("", |o| o.location.as_str()), 1)
            .replacen("{}", &theirs, 1);
        (say("two_states_title"), text)
    }
}

impl Workspace {
    /// One that was never saved counts as none: no file can be it.
    fn known(&self, text: &str) -> Known {
        let id = product::identity_of(text).map(|i| i.0);
        let mut stored = self.docs.iter().filter(|e| e.session.location.is_some());
        let Some(e) = stored.find(|e| Some(&e.session.cx.doc.meta.id) == id.as_ref()) else {
            return Known::New;
        };
        let s = &e.session;
        let same = s.read_mark == Some(file_mark(text.as_bytes()))
            || Document::read(text).is_ok_and(|file| s.cx.doc.is_stored_as(&file));
        match same {
            true => Known::Same(e.id),
            // Not to be read, so no state to choose: opening it says why.
            false if other_version("", text.as_bytes()).is_some() => Known::New,
            false => Known::Other(e.id),
        }
    }

    /// Is the document of `text` open, in another state than the file has?
    pub(super) fn is_other_state(&self, text: &str) -> bool {
        matches!(self.known(text), Known::Other(_))
    }

    /// The front end read `text` at `location`, from which no document is
    /// open. True: its document is open from another place, and what is to be
    /// done was done or is asked.
    pub(super) fn open_elsewhere(&mut self, text: &str, location: &str) -> bool {
        if self.find_location(location).is_some() {
            return false;
        }
        match self.known(text) {
            Known::New => false,
            Known::Same(id) => {
                let known = |t: &Twin| t.document == id && t.location == location;
                if !self.same.twins.iter().any(known) {
                    self.same.twins.push(Twin {
                        document: id,
                        location: location.to_owned(),
                        mark: file_mark(text.as_bytes()),
                    });
                }
                self.activate_document(id);
                self.tell("note_two_places", location);
                true
            }
            Known::Other(id) => {
                self.activate_document(id);
                let s = self.holder_mut();
                s.changed_file = Some(Changed {
                    location: location.to_owned(),
                    bytes: text.as_bytes().to_vec(),
                    maker: None,
                });
                s.confirm = Some(QUESTION);
                true
            }
        }
    }

    pub(super) fn tell(&mut self, key: &'static str, what: &str) {
        let s = self.holder_mut();
        s.cx.note = Some((key, what.to_owned()));
        s.take_note();
    }

    /// The answer to that question; false: another one waits, or none.
    pub(crate) fn answer_two_states(&mut self, answer: Answer) -> bool {
        if self.confirm != Some(QUESTION) {
            return false;
        }
        self.confirm = None;
        let other = self.changed_file.take();
        let (Some(id), Some(other)) = (self.active_document(), other) else {
            return true;
        };
        let Some(text) = String::from_utf8(other.bytes.clone()).ok() else {
            return true;
        };
        match answer {
            // Nothing done here is lost: a changed one stays, as its own.
            Answer::Theirs if self.cx.doc.is_modified() => self.open_theirs(id, other),
            Answer::Theirs => {
                let beside = self.computes_beside();
                let s = self.holder_mut();
                s.compute_beside(beside);
                if s.opened(&text, Some(other.location.clone())) {
                    self.forget_not_found();
                    self.look_for_results(id);
                    self.note_recent();
                    self.tell("note_two_states_theirs", &other.location);
                }
            }
            Answer::OtherName => {
                let mut s = self.fresh_session();
                s.compute_beside(self.computes_beside());
                if !s.opened(&text, None) {
                    self.holder_mut().take_notice_of(&mut s);
                    return true;
                }
                s.cx.doc.meta = s.cx.doc.meta.as_copy();
                s.cx.doc.mark_unsaved();
                self.insert(s);
            }
            Answer::Yes | Answer::No | Answer::Cancel => {}
        }
        true
    }

    /// Document `id` was stored: the other places its state was found in are
    /// read again. A place on another computer of a network is not.
    pub(super) fn look_at_twins(&mut self, id: DocumentId, location: &str) {
        let places = self.same.twins.iter().filter(|t| t.document == id);
        let near = places.filter(|t| !on_another_server(&t.location, Some(location)));
        let near: Vec<String> = near.map(|t| t.location.clone()).collect();
        self.same.look.extend(near);
    }

    pub(super) fn take_look_request(&mut self) -> Option<FileRequest> {
        let location = self.same.look.pop_front()?;
        Some(FileRequest::LookAt { location })
    }

    /// Answers [`FileRequest::LookAt`]: `there` is what the file holds now,
    /// `None` when it could not be read.
    pub fn looked_at(&mut self, location: &str, there: Option<&str>) {
        let Some(k) = (self.same.twins.iter()).position(|t| t.location == location) else {
            return;
        };
        let now = there.map(|t| file_mark(t.as_bytes()));
        match now {
            // As before: a copy, and what was saved is not in it.
            Some(mark) if mark == self.same.twins[k].mark => {
                self.same.twins.remove(k);
                self.tell("note_copy_older", location);
            }
            // The same file by another name.
            Some(mark) => self.same.twins[k].mark = mark,
            None => {
                self.same.twins.remove(k);
            }
        }
    }
}
