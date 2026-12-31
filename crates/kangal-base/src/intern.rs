// SPDX-License-Identifier: AGPL-3.0-or-later
//! Texts and lists that live as long as the program, each kept once.
//!
//! The registry's tables are `&'static`, and so is everything front ends
//! draw a toolbar from (`workbench::Toolbar`). The toolbars a user makes
//! (`toolbar_custom.rs`, docs/design/interface-customize.md) are handed out
//! as the same type, so their names and lists are kept here: equal contents
//! give the same reference, so changing a toolbar back and forth takes no
//! more memory.

use std::collections::BTreeSet;
use std::sync::{Mutex, PoisonError};

static TEXTS: Mutex<BTreeSet<&'static str>> = Mutex::new(BTreeSet::new());
static LISTS: Mutex<Vec<&'static [&'static str]>> = Mutex::new(Vec::new());

/// The kept copy of `text`.
pub fn text(text: &str) -> &'static str {
    let mut all = TEXTS.lock().unwrap_or_else(PoisonError::into_inner);
    kept(&mut all, text)
}

/// The kept copy of a text that comes from a file: `None` when it would be a
/// new one beyond `most`, so that no file fills the memory with them.
pub fn text_within(text: &str, most: usize) -> Option<&'static str> {
    let mut all = TEXTS.lock().unwrap_or_else(PoisonError::into_inner);
    (all.contains(text) || all.len() < most).then(|| kept(&mut all, text))
}

fn kept(all: &mut BTreeSet<&'static str>, text: &str) -> &'static str {
    if let Some(known) = all.get(text) {
        return known;
    }
    let kept: &'static str = Box::leak(text.to_owned().into_boxed_str());
    all.insert(kept);
    kept
}

/// The kept copy of `items` in `store`.
pub fn slice<T: PartialEq>(store: &Mutex<Vec<&'static [T]>>, items: Vec<T>) -> &'static [T] {
    if items.is_empty() {
        return &[];
    }
    let mut all = store.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(known) = all.iter().find(|l| **l == items.as_slice()) {
        return known;
    }
    let kept: &'static [T] = Box::leak(items.into_boxed_slice());
    all.push(kept);
    kept
}

/// The kept copy of a list of names.
pub fn list(items: Vec<&'static str>) -> &'static [&'static str] {
    slice(&LISTS, items)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_contents_are_kept_once() {
        let a = text("user_intern_test");
        let b = text(&String::from("user_intern_test"));
        assert!(std::ptr::eq(a, b));
        let l = list(vec!["a", "b"]);
        assert!(std::ptr::eq(l, list(vec!["a", "b"])));
        assert!(list(Vec::new()).is_empty());
    }

    #[test]
    fn a_new_text_beyond_the_most_is_not_kept() {
        let known = text("known_intern_test");
        assert_eq!(text_within("known_intern_test", 0), Some(known));
        assert_eq!(text_within("new_intern_test", 0), None);
        assert_eq!(
            text_within("new_intern_test", 1_000),
            Some("new_intern_test")
        );
    }
}
