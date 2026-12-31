// SPDX-License-Identifier: AGPL-3.0-or-later
//! The timings of the commands, printed and not judged. By hand, one at a
//! time, in an optimized build; the feature keeps them out of every other
//! build of the tests:
//!
//! ```text
//! cargo test --release -p kangal-commands --features timings --test timings \
//!     -- --ignored --nocapture --test-threads 1 <name>
//! ```

#[allow(unused_imports)] // The names the tests use as `crate::...`.
use kangal_commands::{commands, explode, modules};
#[allow(unused_imports)]
use kangal_core::*;

kangal_commands::install_for_tests!();

#[path = "../common/mod.rs"]
mod common;
#[allow(dead_code)]
#[path = "../support/complex.rs"]
mod complex;
#[allow(dead_code)]
#[path = "../support/parts.rs"]
mod parts;
#[allow(dead_code, unused_imports)]
#[path = "../../../kangal-model/src/test_support/mod.rs"]
mod test_support;

mod large_documents;
mod opening;
mod patterns;
mod registry;
mod sketches;
mod textures;
