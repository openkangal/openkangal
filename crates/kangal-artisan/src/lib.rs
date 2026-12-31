// SPDX-License-Identifier: AGPL-3.0-or-later
//! Artisan: the engine of OpenKangal's node-graph workbench
//! (docs/design/artisan-core.md).
//!
//! A [`GraphDoc`] holds nodes and wires; a [`Registry`] knows the node
//! types; an [`Executor`] evaluates a graph into [`Tree`]s of [`Value`]s,
//! caching each node's outputs by a key made from everything the node
//! reads. This crate knows nothing of parts or windows: kangal-core stores a
//! graph in a feature and turns published outputs into parameters and
//! points.

pub mod angle;
pub mod columns;
pub mod exec;
pub mod graph;
pub mod hash;
pub mod node;
pub mod nodes;
pub mod path_rule;
pub mod place;
pub mod registry;
pub mod tree;
pub mod value;

pub use exec::{Evaluation, Executor, Limits, NodeResult, NodeState};
pub use graph::{
    Graph, GraphDoc, GraphError, Layout, Node, NodeId, OutputKind, PortRef, Published, Wire,
};
pub use node::{Access, Call, Group, Input, Matching, NodeDef, Output, PortFlags, PortSpec};
pub use registry::Registry;
pub use tree::{Path, Tree};
pub use value::{
    convert, Domain, Geometry, GeometryData, GeometryKind, Handle, Plane, Value, ValueType,
};

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// Stops a run between nodes and between a node's iterations. Clones
/// share the flag, so another thread (or a later frame) can cancel.
#[derive(Clone, Debug, Default)]
pub struct CancelToken(Arc<AtomicBool>);

impl CancelToken {
    pub fn new() -> CancelToken {
        CancelToken::default()
    }

    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}
