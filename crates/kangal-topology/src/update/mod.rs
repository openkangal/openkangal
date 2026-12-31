// SPDX-License-Identifier: AGPL-3.0-or-later
//! How the numbers change from round to round.

mod criteria;
mod moving;
mod trust;

#[cfg(test)]
mod update_tests;

pub(crate) use criteria::fill;
pub(crate) use moving::{Moving, Slopes};
pub(crate) use trust::{Measure, Trust};
