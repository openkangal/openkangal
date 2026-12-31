// SPDX-License-Identifier: AGPL-3.0-or-later
//! The texts of module `assembly`, by what they are about.

mod constraints;
mod moves;
mod structure;
mod tools;

/// Every table, in the order they are registered.
pub(super) const ALL: [&[(&str, &str, &str)]; 4] =
    [structure::TEXT, moves::TEXT, constraints::TEXT, tools::TEXT];
