// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a key press runs (docs/design/shortcuts.md, "Two keys"): a shortcut of
//! one key at once, one of two keys after the second. Between them the
//! session waits a moment and says which second keys there are.

use crate::i18n::tr;
use crate::session::Session;
use crate::shortcuts::{Shortcut, Stroke, SECOND_KEY_WAIT};

/// So many second keys are told; the rest are counted.
const TOLD: usize = 8;

/// What a key press did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyPress {
    /// The front end runs this command.
    Runs(&'static str),
    /// It starts shortcuts of two keys: the next key decides.
    Waits,
    /// Nothing, or it ended the wait.
    Nothing,
}

/// A first key that waits for the second one.
#[derive(Clone, Debug)]
pub(crate) struct Waiting {
    first: Stroke,
    since: f64,
    /// The commands that count where the key was pressed; empty: all.
    among: &'static [&'static str],
}

impl Session {
    /// The key `s` went down at `now` (seconds of any clock that only goes
    /// on). With `among` only these commands count (over a canvas that has
    /// keys of its own).
    pub fn press_key(&mut self, s: Stroke, now: f64, among: &'static [&'static str]) -> KeyPress {
        let counts = |id: &&'static str| among.is_empty() || among.contains(id);
        self.shortcut_wait_until(now);
        if let Some(wait) = self.shortcut_wait.take() {
            let both = Shortcut::pair(wait.first, s);
            if let Some(id) = self.shortcut_command(&both).filter(counts) {
                return KeyPress::Runs(id);
            }
            // Any other key ends the wait and does what it always does.
        }
        if let Some(id) = self.shortcut_command(&s.into()).filter(counts) {
            return KeyPress::Runs(id);
        }
        let mut second = self.shortcut_bindings.following(&s).into_iter();
        if !second.any(|(_, id)| counts(&id)) {
            return KeyPress::Nothing;
        }
        self.shortcut_wait = Some(Waiting {
            first: s,
            since: now,
            among,
        });
        KeyPress::Waits
    }

    /// Time went on: ends a wait that lasted too long. The seconds left of
    /// one that goes on.
    pub fn shortcut_wait_until(&mut self, now: f64) -> Option<f64> {
        let left = |w: &Waiting| w.since + SECOND_KEY_WAIT - now;
        self.shortcut_wait.take_if(|w| left(w) <= 0.0);
        self.shortcut_wait.as_ref().map(left)
    }

    /// Ends the wait (Esc, a click, typing in a field); true when there was one.
    pub fn end_shortcut_wait(&mut self) -> bool {
        self.shortcut_wait.take().is_some()
    }

    /// The line of the status bar during the wait: "S, then: R Rectangle, T
    /// Trim (Esc stops)".
    pub fn shortcut_wait_text(&self) -> Option<String> {
        let wait = self.shortcut_wait.as_ref()?;
        let counts = |id: &str| wait.among.is_empty() || wait.among.contains(&id);
        let mut all = self.shortcut_bindings.following(&wait.first);
        all.retain(|(_, id)| counts(id));
        let name = |id: &str| self.command_name(id).trim_end_matches("...").to_owned();
        let told = all.iter().take(TOLD);
        let mut told: Vec<String> = told.map(|(s, id)| format!("{s} {}", name(id))).collect();
        if all.len() > TOLD {
            told.push(format!("+{}", all.len() - TOLD));
        }
        let text = tr(self.lang, "sc_waits");
        let text = text.replacen("{}", &wait.first.to_string(), 1);
        Some(text.replacen("{}", &told.join(", "), 1))
    }
}
