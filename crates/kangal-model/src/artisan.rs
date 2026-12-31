// SPDX-License-Identifier: AGPL-3.0-or-later
//! Artisan in the part (docs/design/artisan-core.md §6): a node graph kept
//! in a feature, `Artisan.N`, evaluated at each update. Its published
//! numbers are parameters of the feature (`Artisan.1\count`), read by
//! formulas like any other; its published points are a point body that
//! other features use (a user pattern's positions).
//!
//! The engine is `kangal-artisan`; this file adds what needs the part: the
//! part parameter node (a parameter's value, filled in at each update) and
//! the expression node (the part's formula language), and the geometry
//! of §12: the reference node (artisan_part.rs), the geometry nodes
//! (artisan_nodes.rs) and the body the output nodes give.

use crate::body::{Body, Detail, Failure};
use crate::doc::{Document, FeatureId, FeatureKind};
use crate::naming::{FaceName, Role, SubRef};
use crate::params::{expr, ParamRef};
use crate::sketch::ElementId;
use glam::DVec3;
use kangal_artisan::{
    GraphDoc, Matching, NodeId, NodeState, OutputKind, PortFlags, PortRef, Registry, Value,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;

mod blocks;
mod evaluation;
mod listing;
mod running;

pub use crate::artisan_dimension::DIMENSION;
pub use crate::artisan_fragment::Fragment;
pub use crate::artisan_part::{OUTPUT, REFERENCE};
pub use crate::artisan_texture::{TextureOutput, TEXTURE};

pub use blocks::{offer_nodes, registry};
use evaluation::still_valid;
pub use evaluation::{evaluate, points_of, prepared, ready_in, stamp, Ready};
pub use kangal_artisan as engine;
pub use listing::{catalogue_json, own_ports_json, types_json};
pub(crate) use running::forget;
pub use running::{at_once, run_graph, set_time_budget, INTERRUPTED, TIME_BUDGET_MS};

/// The node type that gives a part parameter's value.
pub const PARAMETER: &str = "part.parameter@1";
/// The node type that evaluates a formula of its inputs a, b, c and d.
pub const EXPRESSION: &str = "part.expression@1";

/// An Artisan feature: the graph as stored, and what its last evaluation
/// published (not stored: every update makes it again).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Artisan {
    #[serde(flatten)]
    pub graph: GraphDoc,
    #[serde(skip)]
    pub results: Arc<Results>,
}

/// Two Artisan features are the same when their graphs are: the results
/// follow from the graph and the part.
impl PartialEq for Artisan {
    fn eq(&self, other: &Self) -> bool {
        self.graph == other.graph
    }
}

/// The points one published output gave.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PointOutput {
    /// The output's id in the graph (never reused): what the points are
    /// named by.
    pub id: u32,
    pub name: String,
    pub points: Vec<DVec3>,
}

/// The geometry one node's output gave, described for previews: how many
/// items, what the first few are, and the box of them all.
#[derive(Clone, Debug, PartialEq)]
pub struct Preview {
    pub node: NodeId,
    pub port: String,
    /// Curves, surfaces and bodies in the output.
    pub items: usize,
    /// One line for each of the first [`PREVIEW_LINES`].
    pub summaries: Vec<String>,
    /// The box of every item, when they have one.
    pub bounds: Option<(DVec3, DVec3)>,
}

/// How many items a preview describes one by one.
pub const PREVIEW_LINES: usize = 8;

/// What an evaluation published, and how each node went.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Results {
    /// The feature's parameters: path (an output's name, `name.k` when it
    /// gives several values) and value.
    pub numbers: Vec<(String, f64)>,
    pub points: Vec<PointOutput>,
    pub states: Vec<(NodeId, NodeState)>,
    /// The first published output that failed: the feature fails.
    pub error: Option<String>,
    /// The geometry each output node gave (by node id): the feature's
    /// body (artisan_part::bake).
    pub geometry: Vec<(u32, Vec<Value>)>,
    /// The fields or meshes of the *Texture to part* blocks: the feature's
    /// texture (artisan_texture::made).
    pub texture: TextureOutput,
    /// What each reference node read from the part at the last update: it
    /// is given the same until the next update reads the part again.
    pub inputs: BTreeMap<NodeId, Vec<Value>>,
    /// The geometry outputs of every node, described.
    pub previews: Vec<Preview>,
    /// What the dimension blocks write into the part (artisan_dimension.rs).
    pub writes: Vec<crate::artisan_dimension::Write>,
    /// The items of catalogues it uses, for the part list (item/bought.rs).
    pub bought: Vec<crate::item::Bought>,
    /// What they were made of, but for the geometry read (`inputs`): the
    /// graph with the numbers it reads ([`stamp`]). `None`: the run did not
    /// end.
    pub stamp: Option<u64>,
    /// How long the blocks took when they ran, in milliseconds.
    pub took: f64,
    /// They come from a file: no block of the graph ran in this program.
    pub from_file: bool,
    /// An earlier version of the program made them
    /// (docs/design/kept-geometry.md).
    pub earlier: bool,
}

impl Results {
    pub fn number(&self, path: &str) -> Option<f64> {
        self.numbers
            .iter()
            .find(|(p, _)| p.eq_ignore_ascii_case(path))
            .map(|(_, v)| *v)
    }

    /// Without the geometry and the texture its feature was made of.
    pub fn without_geometry(self) -> Results {
        Results {
            geometry: Vec::new(),
            texture: TextureOutput::default(),
            ..self
        }
    }

    /// Every published point, output by output.
    pub fn all_points(&self) -> Vec<DVec3> {
        self.points
            .iter()
            .flat_map(|o| o.points.iter().copied())
            .collect()
    }
}

/// The parameter paths of an output with `n` values: its name when it
/// gives one, `name.1` ... `name.n` when it gives more.
pub fn number_paths(name: &str, n: usize) -> Vec<String> {
    match n {
        0 => Vec::new(),
        1 => vec![name.to_owned()],
        _ => (1..=n).map(|k| format!("{name}.{k}")).collect(),
    }
}

/// The parameter a part parameter node reads.
pub fn parameter_of(node: &kangal_artisan::Node) -> Option<ParamRef> {
    let Some(Value::Text(stored)) = node.options.get("parameter") else {
        return None;
    };
    parameter_in(stored)
}

/// The parameter whose stored form is `stored` (`expr::stored_ref`).
pub fn parameter_in(stored: &str) -> Option<ParamRef> {
    let e = expr::parse(stored, &|_| None).ok()?;
    e.refs().into_iter().next()
}

/// The features whose numbers the graph reads (its part parameter nodes)
/// and whose geometry it reads (its reference nodes).
pub fn reads(a: &Artisan) -> Vec<FeatureId> {
    let nodes = &a.graph.graph.nodes;
    let mut out: Vec<FeatureId> = nodes
        .iter()
        .filter(|n| crate::artisan_dimension::reads_parameter(&a.graph.graph, n))
        .filter_map(|n| parameter_of(n)?.feature_id())
        .chain(
            nodes
                .iter()
                .filter(|n| n.ty == REFERENCE)
                .filter_map(crate::artisan_part::reference_of)
                .flat_map(|r| r.features()),
        )
        .collect();
    out.sort();
    out.dedup();
    out
}

/// The name of point `k` of the output with id `output`.
pub fn point_name(feature: FeatureId, output: u32, k: usize) -> FaceName {
    FaceName {
        feature,
        role: Role::Side,
        element: ElementId(output),
        piece: k as u32,
        instance: None,
        seen: None,
    }
}

/// The body of an Artisan feature from what its evaluation `r` gave: the
/// geometry of its output nodes (artisan_part::bake), else a point body of
/// every published point, each named by its output and its place in it.
pub fn body(id: FeatureId, r: &Results) -> Result<Body, Failure> {
    if let Some(e) = &r.error {
        return Err(Failure {
            key: "err_artisan",
            detail: Some(Detail::raw(e.clone())),
        });
    }
    if let Some(made) = crate::artisan_part::bake(id, &r.geometry) {
        return made;
    }
    let points = r.all_points();
    if points.is_empty() {
        return Ok(Body::new(Default::default(), Vec::new()));
    }
    let solid = kangal_kernel::body::point_body(&points).map_err(|e| Failure {
        key: "err_gsd_failed",
        detail: Some(Detail::raw(e.to_string())),
    })?;
    let lone = r
        .points
        .iter()
        .flat_map(|o| (0..o.points.len()).map(move |k| point_name(id, o.id, k)))
        .enumerate()
        .map(|(i, n)| (SubRef::Vertex(i), n))
        .collect();
    Ok(Body::with_lone(solid, lone))
}

impl Document {
    /// Evaluates every Artisan feature, in update order (a graph that
    /// reads another's numbers after it, wherever it is in the tree), and
    /// keeps what each published (its parameters) and writes what its
    /// dimension blocks drive. True when a number changed, so formulas
    /// that read one run again.
    pub fn apply_artisan(&mut self) -> bool {
        let order = self.order();
        let ids: Vec<FeatureId> = order
            .order
            .iter()
            .chain(&order.cyclic)
            .copied()
            .filter(|id| {
                self.feature(*id)
                    .is_some_and(|f| matches!(f.kind, FeatureKind::Artisan(_)))
            })
            .collect();
        let mut changed = false;
        for id in ids {
            let Some(FeatureKind::Artisan(a)) = self.feature(id).map(|f| &f.kind) else {
                continue;
            };
            // A texture it reads came without its expression: the update
            // makes that first, and runs the graph.
            let unbound = |v: &Value| matches!(v, Value::Text(t) if t == crate::implicit::UNBOUND);
            if a.results.stamp.is_some() && a.results.inputs.values().flatten().any(unbound) {
                continue;
            }
            // What the last update gave, or an opening found kept, stands
            // while nothing the graph reads changed.
            let r = match still_valid(self, id, a) {
                true => a.results.clone(),
                false => Arc::new(evaluate(self, id, a)),
            };
            // A graph stopped by Cancel keeps what it published before.
            if r.error.as_deref() == Some(INTERRUPTED) {
                continue;
            }
            // So does one that took too long, and says so.
            let r = match r.stamp {
                Some(_) => r,
                None => Arc::new(Results {
                    error: r.error.clone(),
                    stamp: None,
                    ..(*a.results).clone()
                }),
            };
            let writes: Vec<(ParamRef, f64)> = r
                .writes
                .iter()
                .filter(|w| self.param_value(&w.target).map(|p| p.0) != Some(w.value))
                .map(|w| (w.target.clone(), w.value))
                .collect();
            changed |= a.results.numbers != r.numbers || !writes.is_empty();
            if !Arc::ptr_eq(&a.results, &r) && a.results != r {
                if let Some(FeatureKind::Artisan(a)) = self.feature_mut(id).map(|f| &mut f.kind) {
                    a.results = r;
                }
            }
            for (target, value) in writes {
                self.write_param(&target, value);
            }
        }
        changed
    }
}

impl Artisan {
    /// The graph as stored and what its last update gave: each node's
    /// state, the published numbers and points, the first failure.
    pub fn to_json(&self) -> serde_json::Value {
        use serde_json::json;
        let states: Vec<_> = self
            .results
            .states
            .iter()
            .map(|(id, state)| {
                let (name, detail) = match state {
                    NodeState::Ok => ("ok", json!(null)),
                    NodeState::Warning(w) => ("warning", json!(w)),
                    NodeState::Error(e) => ("error", json!(e)),
                    NodeState::Stale => ("stale", json!(null)),
                };
                json!({ "node": id, "state": name, "detail": detail })
            })
            .collect();
        let points: Vec<_> = self
            .results
            .points
            .iter()
            .map(|o| {
                json!({
                    "name": o.name,
                    "points": o.points.iter().map(|p| [p.x, p.y, p.z]).collect::<Vec<_>>(),
                })
            })
            .collect();
        json!({
            "graph": self.graph,
            "ports": own_ports_json(registry(), &self.graph.graph),
            "states": states,
            "numbers": self.results.numbers.iter().map(|(n, v)| json!({ "name": n, "value": v })).collect::<Vec<_>>(),
            "points": points,
            "error": self.results.error,
            "made_by_earlier_version": self.results.earlier,
        })
    }
}

/// One change to a graph: what the Session, the journal and MCP report.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "edit", rename_all = "snake_case")]
pub enum ArtisanEdit {
    /// Adds a node of a type (`math.add@1`), drawn at `at` when given.
    AddNode {
        #[serde(rename = "type")]
        ty: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        at: Option<[f32; 2]>,
    },
    RemoveNode {
        node: NodeId,
    },
    /// Values typed into an input; none clears it.
    SetConstant {
        node: NodeId,
        port: String,
        values: Vec<Value>,
    },
    /// A node's setting. A part parameter's `parameter` is given by name
    /// and kept by reference.
    SetOption {
        node: NodeId,
        name: String,
        value: Value,
    },
    SetFlags {
        node: NodeId,
        port: String,
        flags: PortFlags,
    },
    SetMatching {
        node: NodeId,
        matching: Matching,
        #[serde(default)]
        by_order: bool,
    },
    Connect {
        from: PortRef,
        to: PortRef,
    },
    Disconnect {
        from: PortRef,
        to: PortRef,
    },
    Publish {
        name: String,
        kind: OutputKind,
        from: PortRef,
    },
    Unpublish {
        name: String,
    },
    /// Where a node is drawn (layout only).
    Move {
        node: NodeId,
        at: [f32; 2],
    },
    /// Names, groups, notes and previews (artisan_layout_edits.rs).
    Layout {
        change: crate::artisan_layout_edits::LayoutEdit,
    },
    /// Several blocks as one, and back (artisan_cluster.rs).
    Cluster {
        change: crate::artisan_cluster::ClusterEdit,
    },
    /// The items of a catalogue (item/edit.rs).
    Catalogue {
        node: NodeId,
        change: crate::item::CatalogueEdit,
    },
    /// What a part geometry node reads: a feature, a face, edge or vertex
    /// by its name, a sketch element, an axis system's part.
    SetReference {
        node: NodeId,
        reference: crate::doc::Reference,
    },
    /// Copies of nodes with the wires among them (a copy and paste), drawn
    /// `offset` from where the copied nodes were. Returns the first new
    /// node's id; the new ids are consecutive, in the fragment's order.
    Paste {
        fragment: Fragment,
        #[serde(default)]
        offset: [f32; 2],
    },
}

#[cfg(test)]
mod flange_tests;
#[cfg(test)]
mod tests;
