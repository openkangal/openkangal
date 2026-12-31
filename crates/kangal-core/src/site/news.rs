// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the program remembers of the notices: when it asked, what the site
//! answered, what the person has read, done with or skipped. It is kept on
//! this computer only (docs/design/site.md, "Notices").

use super::notices::{self, Reader, Told};
use serde::{Deserialize, Serialize};

/// The program asks once in a day; without a connection again after an hour.
pub(super) const DAY: u64 = 24 * 3600;
const HOUR: u64 = 3600;

/// What stays from one run to the next.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Known {
    /// The person has answered the word that the program asks.
    pub told: bool,
    /// The question stood over the view once; from then on it is at the bell only.
    pub shown: bool,
    /// The site the rest came from.
    pub base: String,
    /// When it answered last, in seconds since 1970.
    pub asked: u64,
    pub etag: Option<String>,
    pub answer: String,
    pub read: Vec<String>,
    pub done: Vec<String>,
    /// The version the person does not want to hear of.
    pub skipped: String,
}

/// How the last asking went, for the window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Check {
    #[default]
    None,
    Asking,
    Answered,
    Unreached,
}

#[derive(Debug, Default)]
pub(super) struct News {
    pub known: Known,
    /// `known` as the front end has stored it.
    pub stored: Known,
    pub told: Told,
    /// The hour, the language and the site `told` was read for.
    read_for: Option<(u64, &'static str, String)>,
    /// When it was tried last in this run.
    tried: Option<u64>,
    pub check: Check,
    pub open: bool,
    /// The question went with the mark of the answer that is known, so "not
    /// modified" is an answer to it.
    marked: bool,
}

/// Is `etag` one to keep and send again? It is of no use to the program, so a
/// long or an odd one is left out.
fn is_mark(etag: &str) -> bool {
    etag.len() <= 256 && etag.bytes().all(|b| b.is_ascii_graphic())
}

impl News {
    /// Is it time to ask `base` again?
    pub fn is_due(&self, base: &str, now: u64) -> bool {
        let past = |then: u64, pause: u64| now >= then.saturating_add(pause) || now < then;
        now > 0
            && self.check != Check::Asking
            && (self.known.base != base
                || past(self.known.asked, DAY) && self.tried.is_none_or(|t| past(t, HOUR)))
    }

    /// Begins to ask `base`; the mark of the answer that is there.
    pub fn begin(&mut self, base: &str, now: u64) -> Option<String> {
        self.tried = Some(now);
        self.check = Check::Asking;
        if self.known.base != base {
            self.known.base = base.to_owned();
            self.known.asked = 0;
            self.known.answer.clear();
            self.known.etag = None;
        }
        self.marked = self.known.etag.is_some();
        self.known.etag.clone()
    }

    pub fn answered(&mut self, answer: Option<super::Answer>, now: u64) {
        let Some(answer) = answer else {
            self.check = Check::Unreached;
            return;
        };
        // Something in front of the site may say "not modified" to anybody.
        if answer.status != 200 && !(answer.status == 304 && self.marked) {
            self.check = Check::Unreached;
            return;
        }
        self.check = Check::Answered;
        self.known.asked = now;
        if answer.status == 200 {
            self.known.answer = String::from_utf8(answer.body).unwrap_or_default();
            self.known.etag = answer.etag.filter(|e| is_mark(e));
            self.read_for = None;
        }
    }

    /// Reads the answer anew when the hour, the language or the site is
    /// another one. `true` when it did.
    pub fn follow(&mut self, base: &str, language: &'static str, now: u64) -> bool {
        let state = (now / HOUR, language);
        let same = |(h, l, b): &(u64, &'static str, String)| (*h, *l) == state && b == base;
        if self.read_for.as_ref().is_some_and(same) {
            return false;
        }
        self.read_for = Some((state.0, state.1, base.to_owned()));
        let reader = Reader {
            version: crate::version::NUMBER,
            system: notices::system(),
            language,
            now: &crate::platform::rfc3339(now),
            base,
        };
        let known = self.known.base == base;
        let told = known.then(|| notices::read(self.known.answer.as_bytes(), &reader));
        self.told = told.flatten().unwrap_or_default();
        true
    }

    /// Marks `id` in one of the lists of `known`; the lists stay short.
    pub fn mark(list: &mut Vec<String>, id: &str) {
        const MOST: usize = 200;
        if !list.iter().any(|i| i == id) {
            list.push(id.to_owned());
        }
        let over = list.len().saturating_sub(MOST);
        list.drain(..over);
    }
}
