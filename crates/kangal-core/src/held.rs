// SPDX-License-Identifier: AGPL-3.0-or-later
//! One value several holders use, also from the worker that has the workspace
//! for a while (docs/design/long-operations.md).

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// `Rc<RefCell<T>>` for holders on more than one thread. One borrow at a
/// time: a second one waits for the first, so none is kept while another is
/// asked for.
#[derive(Debug, Default)]
pub struct Shared<T>(Arc<Mutex<T>>);

impl<T> Clone for Shared<T> {
    fn clone(&self) -> Self {
        Shared(self.0.clone())
    }
}

impl<T> Shared<T> {
    pub fn new(value: T) -> Shared<T> {
        Shared(Arc::new(Mutex::new(value)))
    }

    /// The value, to read. A holder that failed leaves it as it is.
    pub fn borrow(&self) -> MutexGuard<'_, T> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The value, to change.
    pub fn borrow_mut(&self) -> MutexGuard<'_, T> {
        self.borrow()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn another_thread_changes_what_the_first_one_reads() {
        let one = Shared::new(vec![1]);
        let two = one.clone();
        std::thread::spawn(move || two.borrow_mut().push(2))
            .join()
            .unwrap();
        assert_eq!(*one.borrow(), [1, 2]);
    }

    #[test]
    fn a_holder_that_failed_does_not_lock_the_others_out() {
        let one = Shared::new(1);
        let two = one.clone();
        let failed = std::thread::spawn(move || {
            let _held = two.borrow();
            std::panic::resume_unwind(Box::new(()));
        });
        assert!(failed.join().is_err());
        assert_eq!(*one.borrow(), 1);
    }
}
