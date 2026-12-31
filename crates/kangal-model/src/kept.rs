// SPDX-License-Identifier: AGPL-3.0-or-later
//! What was read from the text of a setting, kept: a catalogue, the blocks of
//! a cluster. The canvas asks for it at every frame and a run for every item,
//! so the last few are not read again.

use std::sync::{Arc, Mutex, PoisonError};

pub(crate) type Read<T> = Result<Arc<T>, String>;

pub(crate) struct Kept<T> {
    /// The last ones used, the newest at the end.
    last: Mutex<Vec<(String, Read<T>)>>,
    most: usize,
}

impl<T> Kept<T> {
    /// Keeps the last `most`.
    pub(crate) const fn new(most: usize) -> Kept<T> {
        Kept {
            last: Mutex::new(Vec::new()),
            most,
        }
    }

    /// What `text` stands for, by `read` where it is not known yet.
    pub(crate) fn get(&self, text: &str, read: impl FnOnce(&str) -> Result<T, String>) -> Read<T> {
        let lock = || self.last.lock().unwrap_or_else(PoisonError::into_inner);
        {
            let mut last = lock();
            if let Some(at) = last.iter().rposition(|(own, _)| own == text) {
                let found = last.remove(at);
                let out = found.1.clone();
                last.push(found);
                return out;
            }
        }
        // Not under the lock: reading may take a while.
        let out = read(text).map(Arc::new);
        let mut last = lock();
        if last.len() >= self.most {
            drop(last.remove(0));
        }
        last.push((text.to_owned(), out.clone()));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_read_once_while_it_is_among_the_last() {
        let kept: Kept<usize> = Kept::new(2);
        let reads = std::cell::Cell::new(0);
        let get = |t: &str| {
            let read = |t: &str| {
                reads.set(reads.get() + 1);
                t.parse().map_err(|_| "no number".to_owned())
            };
            kept.get(t, read).map(|v| *v)
        };
        assert_eq!((get("1"), get("1"), reads.get()), (Ok(1), Ok(1), 1));
        assert!(get("x").is_err() && get("x").is_err());
        assert_eq!(reads.get(), 2);
        assert_eq!((get("2"), get("1"), reads.get()), (Ok(2), Ok(1), 4));
    }
}
