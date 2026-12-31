// SPDX-License-Identifier: AGPL-3.0-or-later
//! The share of parts that fail when dimensions, loads and materials scatter
//! (docs/design/scatter.md): counted on parts drawn by chance, computed one by
//! one or read from fits that were tested, or for small shares from the
//! likeliest failure. [`stays_good`] looks for the best design that stays good.
//!
//! The inputs are taken as independent of each other.

mod direct;
mod inputs;
mod robust;
mod samples;
mod share;

pub use direct::{around, likeliest, Likeliest, Weighed};
pub use inputs::Law;
pub use robust::{stays_good, Judged, Robust, Wanted};
pub use samples::{counted, drawn, on_fits, Basis, Share};
pub(crate) use share::within_95;

/// How far a part with these inputs is from failing: above 0 it holds, at 0 or
/// below it fails; none: it could not be computed.
pub type Margin<'a> = &'a mut dyn FnMut(&[f64]) -> Option<f64>;

/// Why there is no share.
#[derive(Clone, Debug, PartialEq)]
pub enum NoShare {
    /// Nothing scatters.
    NoInput,
    /// The law of this input has no sound numbers.
    Law(usize),
    NoParts,
    /// This fit does not foretell its own runs.
    BadFit(usize),
    /// So much of the parts, 0 to 1, lies outside the runs of the fits.
    Outside(f64),
    /// The part with these inputs gave no number.
    NoValue(Vec<f64>),
    /// The margin does not change with the inputs.
    Flat,
    /// The likeliest failure was not found in so many steps as are allowed.
    NotSettled,
    /// Too few of the parts around the likeliest failure fail.
    TooFewFailures,
    /// Of the best design still this share of the parts breaks a limit.
    NoneHolds(f64),
}

fn all_usable(laws: &[Law]) -> Result<(), NoShare> {
    if laws.iter().all(|l| matches!(l, Law::Fixed(_))) {
        return Err(NoShare::NoInput);
    }
    match laws.iter().position(|l| !l.is_usable()) {
        Some(n) => Err(NoShare::Law(n)),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests;
