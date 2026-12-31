// SPDX-License-Identifier: AGPL-3.0-or-later
//! Answers that came when nobody waited for them any more (docs/design/mcp.md
//! §7, "Long operations"): each is kept for the client that made the call, and
//! `running_work` gives it.

use serde_json::{json, Value};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;

const WAITS: u8 = 0;
const GONE: u8 = 1;
const ANSWERED: u8 = 2;

/// Whether somebody waits for the answer of one call. The one who waits and
/// the one who answers may be done at the same moment; only the first of them
/// has its way.
#[derive(Clone, Default)]
pub struct Wait(Arc<AtomicU8>);

impl Wait {
    fn becomes(&self, now: u8) -> bool {
        let order = Ordering::SeqCst;
        (self.0.compare_exchange(WAITS, now, order, order)).is_ok()
    }

    /// Nobody waits from now on. `false`: the answer is ready and comes now.
    pub fn leave(&self) -> bool {
        self.becomes(GONE)
    }

    /// The answer is ready. `false`: nobody waits for it any more.
    pub fn answer(&self) -> bool {
        self.becomes(ANSWERED) || self.0.load(Ordering::SeqCst) == ANSWERED
    }
}

/// An answer that is kept.
pub struct Late {
    pub client: String,
    pub tool: String,
    pub seconds: Option<u64>,
    pub is_error: bool,
    pub text: String,
    /// How to read on in a text that was cut, or why there is no picture.
    pub note: Option<String>,
}

impl Late {
    /// What it was the answer to.
    fn of(&self) -> Value {
        json!({"tool": self.tool, "seconds": self.seconds, "is_error": self.is_error})
    }

    fn answer(&self) -> Value {
        serde_json::from_str(&self.text).unwrap_or_else(|_| Value::String(self.text.clone()))
    }
}

/// So many are kept of one client, and of all together,
const OF_ONE: usize = 4;
const OF_ALL: usize = 32;
/// and so many bytes; the last one always.
const BYTES: usize = 32 << 20;

/// The answers kept, the oldest first.
#[derive(Default)]
pub struct LateAnswers(VecDeque<Late>);

impl LateAnswers {
    pub fn keep(&mut self, late: Late) {
        let of_client = |l: &&Late| l.client == late.client;
        if self.0.iter().filter(of_client).count() >= OF_ONE {
            let oldest = self.0.iter().position(|l| l.client == late.client);
            oldest.and_then(|at| self.0.remove(at));
        }
        self.0.push_back(late);
        let bytes = |kept: &VecDeque<Late>| kept.iter().map(|l| l.text.len()).sum::<usize>();
        while self.0.len() > 1 && (self.0.len() > OF_ALL || bytes(&self.0) > BYTES) {
            self.0.pop_front();
        }
    }

    /// `client` has gone on to other work.
    pub fn forget(&mut self, client: &str) {
        self.0.retain(|l| l.client != client);
    }

    /// Adds those of `client` to `work`, the newest as `answer`.
    pub fn tell(&self, client: &str, work: &mut Value) {
        let mut own = self.0.iter().rev().filter(|l| l.client == client);
        let Some(last) = own.next() else {
            return;
        };
        work["answer_of"] = last.of();
        work["answer"] = last.answer();
        if let Some(note) = &last.note {
            work["answer_note"] = json!(note);
        }
        let row = |l: &Late| {
            let mut row = l.of();
            row["answer"] = l.answer();
            row["note"] = json!(l.note);
            row
        };
        let earlier: Vec<Value> = own.map(row).collect();
        if !earlier.is_empty() {
            work["earlier_answers"] = json!(earlier);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn late(client: &str, text: &str) -> Late {
        Late {
            client: client.into(),
            tool: "ok".into(),
            seconds: None,
            is_error: false,
            text: text.into(),
            note: None,
        }
    }

    fn told(kept: &LateAnswers, client: &str) -> Value {
        let mut work = json!({});
        kept.tell(client, &mut work);
        work
    }

    #[test]
    fn an_answer_is_for_the_client_that_asked() {
        let mut kept = LateAnswers::default();
        kept.keep(late("a", r#"{"n":1}"#));
        kept.keep(late("b", "plain"));
        kept.keep(late("a", r#"{"n":2}"#));
        let of_a = told(&kept, "a");
        assert_eq!(of_a["answer"]["n"], 2);
        assert_eq!(of_a["earlier_answers"][0]["answer"]["n"], 1);
        assert_eq!(told(&kept, "b")["answer"], "plain");
        assert_eq!(told(&kept, "c"), json!({}));
        kept.forget("a");
        assert_eq!(told(&kept, "a"), json!({}));
        assert_eq!(told(&kept, "b")["answer_of"]["tool"], "ok");
    }

    #[test]
    fn only_so_much_is_kept() {
        let mut kept = LateAnswers::default();
        for _ in 0..OF_ONE + 3 {
            kept.keep(late("a", "x"));
        }
        assert_eq!(kept.0.len(), OF_ONE);
        for n in 0..OF_ALL + 3 {
            kept.keep(late(&n.to_string(), "x"));
        }
        assert_eq!(kept.0.len(), OF_ALL);
        kept.keep(late("large", &"x".repeat(BYTES + 1)));
        assert_eq!(kept.0.len(), 1, "the last one always");
    }

    #[test]
    fn who_leaves_and_who_answers_agree() {
        let wait = Wait::default();
        assert!(wait.answer() && wait.answer());
        assert!(!wait.leave(), "it comes now");
        let wait = Wait::default();
        assert!(wait.leave() && !wait.answer());
    }
}
