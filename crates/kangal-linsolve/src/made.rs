// SPDX-License-Identifier: AGPL-3.0-or-later
//! The size of a factor, and what factors were made: what a computation took,
//! to foretell the next one by (docs/design/told-before.md).

use crate::cholesky::Analysis;
use std::sync::{Mutex, PoisonError};

/// What a factor takes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Size {
    pub unknowns: usize,
    /// Its numbers as they are kept: a little more than those that are not
    /// zero, since columns alike are kept together.
    pub numbers: usize,
    /// The multiplications that make it.
    pub work: f64,
}

/// The factors made since the last [`take`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Made {
    pub factors: usize,
    /// The memory of the largest one.
    pub bytes: usize,
    /// The multiplications of all of them.
    pub work: f64,
}

/// Of the whole process: one that computes a study computes one at a time.
static MADE: Mutex<Made> = Mutex::new(Made {
    factors: 0,
    bytes: 0,
    work: 0.0,
});

/// What was made since the last call, once.
pub fn take() -> Made {
    std::mem::take(&mut MADE.lock().unwrap_or_else(PoisonError::into_inner))
}

pub(crate) fn note(bytes: usize, work: f64) {
    let mut all = MADE.lock().unwrap_or_else(PoisonError::into_inner);
    all.factors += 1;
    all.bytes = all.bytes.max(bytes);
    all.work += work;
}

/// The multiplications that eliminate `width` columns of a block with `height`
/// rows, its own among them: the sum of the squares of the lengths of the
/// columns.
pub(crate) fn work(width: usize, height: usize) -> f64 {
    let (w, h) = (width as f64, height as f64);
    w * h * h - h * w * (w - 1.0) + w * (w - 1.0) * (2.0 * w - 1.0) / 6.0
}

impl Analysis {
    /// The size of the factor, before it is made.
    pub fn size(&self) -> Size {
        Size {
            unknowns: self.tree.inner,
            numbers: self.tree.values(),
            work: self.tree.multiplications(),
        }
    }
}

#[cfg(test)]
#[path = "made_tests.rs"]
mod tests;
