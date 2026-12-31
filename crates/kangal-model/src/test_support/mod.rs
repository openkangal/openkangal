// SPDX-License-Identifier: AGPL-3.0-or-later
//! Helpers for tests, compiled into the tests of this crate and, by path,
//! into those of `kangal-core` and `kangal-commands`: they reach everything through
//! `crate::...`, which names the same modules in all three.

mod all_features;
pub(crate) mod described;
#[path = "../../../kangal-exchange/src/test_support/meshes.rs"]
mod meshes;
#[path = "../../../kangal-exchange/src/test_support/part21.rs"]
mod part21;
pub(crate) mod schema_validator;

pub(crate) use all_features::all_features;
pub(crate) use meshes::cube;
pub(crate) use part21::check_part21;
pub(crate) use schema_validator::{product_schema_errors, schema_errors};
