// SPDX-License-Identifier: AGPL-3.0-or-later
//! Saving over a file somebody else has changed since it was opened or saved
//! here (docs/design/workspace.md, "The file is what counts"): the front end
//! hands over what the file holds now, and the person says what becomes of
//! it. Nothing is written before the answer.

use super::disk::file_mark;
use super::{same_location, DocumentId, Workspace};
use crate::command::FileRequest;
use crate::doc::Document;
use crate::file_version::other_version;
use crate::i18n::tr;
use crate::session::{Answer, Session};

/// The pending question of [`Session::confirm`]: what becomes of the state
/// somebody else saved?
pub(crate) const QUESTION: &str = "file_changed";

/// The answers it takes, with the text ids of their buttons.
pub(crate) const ANSWERS: &[(Answer, &str)] = &[
    (Answer::Yes, "file_changed_save"),
    (Answer::OtherName, "file_changed_other_name"),
    (Answer::Theirs, "file_changed_theirs"),
    (Answer::Cancel, "cancel"),
];

/// The question when another version of the program made what the file holds
/// now: it is neither opened nor written over here.
pub(crate) const OF_ANOTHER_VERSION: &str = "file_changed_version";

pub(crate) const ANSWERS_OF_ANOTHER_VERSION: &[(Answer, &str)] = &[
    (Answer::OtherName, "file_changed_other_name"),
    (Answer::Cancel, "cancel"),
];

/// What the file held when the question was asked.
pub(crate) struct Changed {
    pub(super) location: String,
    pub(super) bytes: Vec<u8>,
    /// The program that made it, when that is another version than this one.
    pub(super) maker: Option<String>,
}

impl Session {
    /// The question's title and text.
    pub(crate) fn changed_question(&self) -> (&'static str, String) {
        let name = &self.cx.doc.state.name;
        let maker = self.changed_file.as_ref().and_then(|c| c.maker.as_ref());
        let text = match maker {
            Some(maker) => tr(self.lang, OF_ANOTHER_VERSION)
                .replacen("{}", name, 1)
                .replacen("{}", maker, 1),
            None => tr(self.lang, "file_changed_ask").replace("{}", name),
        };
        (tr(self.lang, "file_changed_title"), text)
    }

    /// Does the file still hold what was last read from it or saved to it
    /// here? Its bytes tell, else its content: written once more without a
    /// change, there is nothing in it to lose.
    fn is_as_left(&self, bytes: &[u8]) -> bool {
        if self.read_mark == Some(file_mark(bytes)) {
            return true;
        }
        let file = std::str::from_utf8(bytes).ok();
        let Some(file) = file.and_then(|t| Document::read(t).ok()) else {
            return false;
        };
        self.cx.doc.is_stored_as(&file)
    }
}

impl Workspace {
    /// Whether the document of the file request may be written over its own
    /// file, which holds `there` now (`None`: there is no file). When somebody
    /// else has changed it, no: the document is made active and the question
    /// is open, and every save that was to follow waits for the answer.
    pub fn may_save(&mut self, there: Option<Vec<u8>>) -> bool {
        let id = self.file_doc.or(self.active_document());
        let s = self.file_session();
        let (Some(bytes), Some(location)) = (there, s.location.clone()) else {
            return true;
        };
        if s.is_as_left(&bytes) {
            return true;
        }
        let maker = other_version(&location, &bytes).map(|o| o.maker);
        s.confirm = Some(match maker {
            Some(_) => OF_ANOTHER_VERSION,
            None => QUESTION,
        });
        s.changed_file = Some(Changed {
            location,
            bytes,
            maker,
        });
        if let Some(id) = id {
            self.activate_document(id);
        }
        false
    }

    /// The answer to that question; false: another one waits, or none.
    pub(crate) fn answer_changed(&mut self, answer: Answer) -> bool {
        if ![Some(QUESTION), Some(OF_ANOTHER_VERSION)].contains(&self.confirm) {
            return false;
        }
        self.confirm = None;
        let changed = self.changed_file.take();
        let (Some(id), Some(changed)) = (self.active_document(), changed) else {
            return true;
        };
        self.file_doc = Some(id);
        match answer {
            Answer::Yes => {
                // That state and no other: changed once more, it asks again.
                self.read_mark = Some(file_mark(&changed.bytes));
                let location = Some(changed.location);
                self.cx.file_request = Some(FileRequest::Save { location });
            }
            Answer::OtherName => {
                self.cx.file_request = Some(FileRequest::Save { location: None });
            }
            Answer::Theirs => self.open_theirs(id, changed),
            Answer::No | Answer::Cancel => self.file_cancelled(),
        }
        true
    }

    /// Opens the file as it is now. The document here stays open beside it as
    /// one of its own that has no file yet: nothing done in it is lost.
    pub(super) fn open_theirs(&mut self, id: DocumentId, changed: Changed) {
        self.file_cancelled();
        let text = String::from_utf8(changed.bytes).ok();
        let read = text.filter(|t| Document::read(t).is_ok());
        let (Some(text), Some(k)) = (read, self.index(id)) else {
            self.give_notice_of("err_file_changed_damaged", changed.location);
            return;
        };
        let name = self.docs[k].session.cx.doc.state.name.clone();
        self.lose_file(k);
        let s = &mut self.docs[k].session;
        s.take_new_identity();
        s.identity_before_copy = None;
        if self.open_document(&text, Some(changed.location)).is_some() {
            self.note_recent();
            let s = self.holder_mut();
            s.cx.note = Some(("note_file_theirs", name));
            s.take_note();
        }
    }

    /// The program itself is about to write these files: an open document
    /// that lies in one of them knows its content.
    pub(super) fn note_written(&mut self, files: &[(String, String)]) {
        for (location, text) in files {
            for e in &mut self.docs {
                let at = e.session.location.as_deref();
                if at.is_some_and(|a| same_location(a, location)) {
                    e.session.read_mark = Some(file_mark(text.as_bytes()));
                }
            }
        }
    }
}
