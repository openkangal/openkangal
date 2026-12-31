// SPDX-License-Identifier: AGPL-3.0-or-later
//! Helpers for tests, compiled by path into
//! the helpers of the crates above too (`kangal-model/src/test_support/`).

mod meshes;
mod part21;

pub(crate) use meshes::cube;
pub(crate) use part21::check_part21;
