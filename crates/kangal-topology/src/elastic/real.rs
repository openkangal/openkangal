// SPDX-License-Identifier: AGPL-3.0-or-later
//! The two kinds of numbers the operators work in: `f64` for the solution,
//! `f32` for its preconditioner, which need not be exact and is twice as
//! fast that way.

use std::ops::{Add, AddAssign, Mul, Sub};

pub(crate) trait Real:
    Copy
    + Send
    + Sync
    + PartialEq
    + Add<Output = Self>
    + Sub<Output = Self>
    + Mul<Output = Self>
    + AddAssign
{
    const ZERO: Self;
    fn of(v: f64) -> Self;
    fn wide(self) -> f64;
}

impl Real for f64 {
    const ZERO: f64 = 0.0;
    fn of(v: f64) -> f64 {
        v
    }
    fn wide(self) -> f64 {
        self
    }
}

impl Real for f32 {
    const ZERO: f32 = 0.0;
    fn of(v: f64) -> f32 {
        v as f32
    }
    fn wide(self) -> f64 {
        f64::from(self)
    }
}
