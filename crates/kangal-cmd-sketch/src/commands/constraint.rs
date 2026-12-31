// SPDX-License-Identifier: AGPL-3.0-or-later
//! Constraints of a sketch: `fit` says which ones fit the picked geometry, `pick`
//! holds the Constraint and Contact commands, `edit` the window of a dimension.
//! The dialog that lists all that fit is in `constraint_dialog.rs`.

mod edit;
mod fit;
mod pick;

pub use edit::DimensionEdit;
pub(super) use fit::{
    applicable, as_pair, class, existing, existing_pair, line_distance_parallel, picked_ref, Class,
    CHAIN,
};
pub use pick::PickConstraint;
