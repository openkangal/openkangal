// SPDX-License-Identifier: AGPL-3.0-or-later
//! The message a person has to acknowledge (docs/design/mcp.md §3): given in
//! one place, so that the same one given again is known as a new one. A
//! script that repeats a refused call is told of the refusal each time.

use super::Session;
use crate::doc::{LoadError, Problem};
use std::sync::atomic::{AtomicU64, Ordering};

/// How many notices all sessions were given: a call may end in another
/// document than it began in.
static GIVEN: AtomicU64 = AtomicU64::new(0);

impl Session {
    /// Shows the notice `key`, with what it is about.
    pub(crate) fn give_notice(&mut self, key: &'static str, problem: Option<Problem>) {
        self.notice = Some(key);
        self.notice_problem = problem;
        self.notice_number = GIVEN.fetch_add(1, Ordering::Relaxed) + 1;
    }

    /// The work a front end did on a thread of its own ended by a panic.
    pub fn tell_work_failed(&mut self) {
        self.give_notice("err_work_failed", None);
    }

    /// Shows the notice `key` with `detail` in it: a file, a name.
    pub(crate) fn give_notice_of(&mut self, key: &'static str, detail: String) {
        self.give_notice(key, Some(Problem::Product { key, detail }));
    }

    /// Shows the notice of `other`, a session that is not kept.
    pub(crate) fn take_notice_of(&mut self, other: &mut Session) {
        if let Some(key) = other.notice.take() {
            self.give_notice(key, other.notice_problem.take());
        }
    }

    pub fn dismiss_notice(&mut self) {
        self.notice = None;
        self.notice_problem = None;
    }

    /// The notice in the session's language: the message, and for a refused
    /// file what does not hold together in it.
    pub fn notice_text(&self) -> Option<String> {
        let key = self.notice?;
        let problem = self.notice_problem.clone();
        Some(LoadError { key, problem }.text(self.lang))
    }

    /// Does the notice say that something was not done? The others remark on
    /// what was: an import that laid edges onto their faces, a file read
    /// again. Their keys begin with `note_`.
    pub fn notice_refuses(&self) -> bool {
        self.notice.is_some_and(|key| !key.starts_with("note_"))
    }

    /// How many notices were given up to now, in all sessions.
    pub fn notices_given() -> u64 {
        GIVEN.load(Ordering::Relaxed)
    }

    /// Was the notice shown here given after the first `count` of all?
    pub fn notice_given_after(&self, count: u64) -> bool {
        self.notice.is_some() && self.notice_number > count
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_notice_given_again_is_a_new_one() {
        let mut s = Session::new();
        s.give_notice_of("err_import_kind", "a.xyz".into());
        let before = Session::notices_given();
        assert!(!s.notice_given_after(before), "it stood there already");
        s.give_notice("err_file_io", None);
        assert!(s.notice_given_after(before) && s.notice_refuses());
        assert_eq!(s.notice_problem, None, "nothing of the one before");
        let before = Session::notices_given();
        s.give_notice("err_file_io", None);
        assert!(s.notice_given_after(before));
        s.dismiss_notice();
        assert!(!s.notice_given_after(0));
    }
}
