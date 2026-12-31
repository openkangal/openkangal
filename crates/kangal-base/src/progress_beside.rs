// SPDX-License-Identifier: AGPL-3.0-or-later
//! Works done side by side, told by how many of them are done
//! (docs/design/long-operations.md, "More than one thing at once").
//!
//! Decision: of works one after the other the one running now has a number, of
//! works side by side it has none. Counting those begun said "104 of 104" over
//! a full bar while eight pairs of a clash check were still worked on. So these
//! count what is done, and name the one that has run longest: what is waited for.

use crate::progress::Progress;
use std::sync::{Arc, Mutex};

pub struct Beside {
    operation: Option<Arc<Progress>>,
    line: &'static str,
    total: usize,
    works: Mutex<Works>,
}

#[derive(Default)]
struct Works {
    done: usize,
    /// In the order they were begun: their numbers and names.
    running: Vec<(usize, String)>,
}

impl Beside {
    /// `total` works of `operation`; `line`: the text key that tells of them.
    pub fn new(operation: Option<Arc<Progress>>, line: &'static str, total: usize) -> Beside {
        Beside {
            operation,
            line,
            total,
            works: Mutex::default(),
        }
    }

    /// Work `k` begins; `name` is asked only where somebody waits.
    pub fn begin(&self, k: usize, name: impl FnOnce() -> String) {
        self.change(|w| w.running.push((k, name())));
    }

    /// Work `k` rests: it is not done, and will begin again.
    pub fn rest(&self, k: usize) {
        self.change(|w| w.running.retain(|r| r.0 != k));
    }

    /// Work `k` is done.
    pub fn end(&self, k: usize) {
        self.change(|w| {
            w.running.retain(|r| r.0 != k);
            w.done += 1;
        });
    }

    fn change(&self, f: impl FnOnce(&mut Works)) {
        let Some(p) = &self.operation else { return };
        // Held while it is told: the count never goes back.
        let mut works = self.works.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut works);
        let first = works.running.first().map(|r| r.1.as_str());
        p.beside(self.line, first, works.done, self.total);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_is_done_counts() {
        let p = Arc::new(Progress::new());
        let works = Beside::new(Some(p.clone()), "progress_clash", 3);
        let told = || {
            let s = p.status();
            (s.feature.clone(), s.index, s.done())
        };
        for (k, name) in ["A", "B", "C"].into_iter().enumerate() {
            works.begin(k, || name.to_owned());
        }
        // All begun, none done.
        assert_eq!(told(), ("A".to_owned(), 0, Some(0)));
        works.end(1);
        assert_eq!(told(), ("A".to_owned(), 1, Some(333)));
        works.rest(0);
        assert_eq!(told(), ("C".to_owned(), 1, Some(333)));
        works.end(2);
        works.begin(0, || "A".to_owned());
        assert_eq!(told(), ("A".to_owned(), 2, Some(666)));
        works.end(0);
        assert_eq!((p.status().index, p.status().done()), (3, Some(1000)));
    }
}
