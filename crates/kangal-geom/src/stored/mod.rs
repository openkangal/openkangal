// SPDX-License-Identifier: AGPL-3.0-or-later
//! Solids and meshes as bytes, exactly as they are in memory
//! (docs/format/kgeom.md): what a program keeps so that it need not
//! compute them again. Not an exchange format: STEP is.
//!
//! - [`bytes`]: numbers and lists, and a reader that trusts nothing.
//! - [`pool`]: curves and surfaces, each written once however many edges,
//!   faces and bodies lie on it.
//! - [`solid`]: the topology, which names its curves and surfaces by their
//!   place in the pool.
//! - [`mesh`]: the display mesh.
//! - [`sound`]: whether what was read holds together.
//!
//! Every number keeps all its bits, and the same bodies in the same order
//! give the same bytes. What is read has valid indices and passes the
//! constructors of its curves and surfaces.

pub mod bytes;
pub mod mesh;
pub mod pool;
pub mod solid;
pub mod sound;

pub use bytes::{Damaged, Reader, Writer};
pub use pool::{Pool, PoolReader};

#[cfg(test)]
#[path = "stored_tests.rs"]
mod tests;
