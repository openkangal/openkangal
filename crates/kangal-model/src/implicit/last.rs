// SPDX-License-Identifier: AGPL-3.0-or-later
//! The last results of the textures and lattices, which the dialog, its OK and
//! the update share, and how they are let go of.

use std::sync::{Mutex, PoisonError};

/// Empties `last`; what it held is given back after the lock is.
pub(crate) fn take<T: Default>(last: &Mutex<T>) {
    let held = std::mem::take(&mut *last.lock().unwrap_or_else(PoisonError::into_inner));
    drop(held);
}

pub(crate) fn forget() {
    super::convert::forget();
    super::grids::forget();
    super::infill::forget();
    super::rule::forget();
}
