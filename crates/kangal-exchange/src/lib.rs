// SPDX-License-Identifier: AGPL-3.0-or-later
//! Files of other programs (docs/design/core-split.md): the readers
//! ([`import`]) and writers ([`export`]). They know bodies, meshes and
//! drawn sheets; what a document makes of them is above, in `kangal_core::import`
//! and `kangal_core::export`, which pass everything here on.

pub mod export;
pub mod import;
#[cfg(test)]
mod test_support;

pub use kangal_base::{platform, shared};
pub use kangal_kernel as kernel;
