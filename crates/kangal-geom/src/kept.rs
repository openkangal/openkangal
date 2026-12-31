// SPDX-License-Identifier: AGPL-3.0-or-later
//! Values kept from last time, found again by a digest of everything they
//! were made from (docs/design/long-operations.md, "What a face was found
//! to be").
//!
//! A part is built by dozens of operations, and each of them checks, charts
//! and triangulates every face of its inputs and of its result, while only a
//! few faces changed. What is kept is kept for a single face or edge, so a
//! hole in a part with a hundred blades works out its own faces only.
//!
//! Two generations bound the memory: when the young one is full it becomes
//! the old one, and what was not asked for since is dropped. Nothing is kept
//! after a stop ([`crate::interrupt`]).

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};

pub(crate) struct Kept<T> {
    /// The most the young generation holds, in the unit of the sizes given
    /// to [`Kept::put`].
    budget: usize,
    held: Mutex<Option<Held<T>>>,
}

struct Held<T> {
    young: HashMap<u128, (T, usize)>,
    old: HashMap<u128, (T, usize)>,
    size: usize,
}

impl<T> Default for Held<T> {
    fn default() -> Held<T> {
        Held {
            young: HashMap::new(),
            old: HashMap::new(),
            size: 0,
        }
    }
}

impl<T: Clone> Held<T> {
    fn put(&mut self, key: u128, value: T, size: usize, budget: usize) {
        if self.size + size > budget {
            self.old = std::mem::take(&mut self.young);
            self.size = 0;
        }
        if self.young.insert(key, (value, size)).is_none() {
            self.size += size;
        }
    }
}

impl<T: Clone> Kept<T> {
    /// A store of at most about twice `budget`.
    pub const fn new(budget: usize) -> Kept<T> {
        Kept {
            budget,
            held: Mutex::new(None),
        }
    }

    /// `None` after a panic elsewhere: then nothing is kept any more.
    fn held(&self) -> Option<MutexGuard<'_, Option<Held<T>>>> {
        self.held.lock().ok()
    }

    pub fn get(&self, key: u128) -> Option<T> {
        let mut guard = self.held()?;
        let held = guard.as_mut()?;
        if let Some((value, _)) = held.young.get(&key) {
            return Some(value.clone());
        }
        let (value, size) = held.old.remove(&key)?;
        held.put(key, value.clone(), size, self.budget);
        Some(value)
    }

    /// Keeps `value`, of about `size`, unless the operation was stopped.
    pub fn put(&self, key: u128, value: T, size: usize) {
        if size > self.budget || crate::interrupt::stopped() {
            return;
        }
        if let Some(mut guard) = self.held() {
            guard
                .get_or_insert_with(Held::default)
                .put(key, value, size, self.budget);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_asked_for_outlives_what_is_not() {
        let kept = Kept::new(4);
        for k in 0..20 {
            kept.put(k, k, 1);
            assert_eq!(kept.get(0), Some(0), "after {k}");
        }
        assert_eq!(kept.get(3), None);
        assert_eq!(kept.get(19), Some(19));
        // Too large to be kept, and nothing else goes for it.
        kept.put(100, 100, 5);
        assert_eq!(kept.get(100), None);
        assert_eq!(kept.get(19), Some(19));
    }

    #[test]
    fn nothing_is_kept_after_a_stop() {
        let kept = Kept::new(4);
        {
            let _stop = crate::interrupt::install(Some(std::sync::Arc::new(|| true)));
            kept.put(1, 1, 1);
        }
        assert_eq!(kept.get(1), None);
    }
}
