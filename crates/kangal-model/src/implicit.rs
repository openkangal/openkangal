// SPDX-License-Identifier: AGPL-3.0-or-later
//! Implicit bodies in parts: the Generative Texture features
//! (docs/design/implicit-core.md §11).
//!
//! An [`ImplicitBody`] (`FeatureKind::Implicit`) is defined by an
//! `kangal-implicit` expression stored as JSON. Its numbers are named
//! parameters (`{"param": "Cell"}` in the JSON), so they are edited,
//! driven by formulas and listed like any feature's parameters, and a later
//! version can put a field where a constant stands. Its leaves `in0`,
//! `in1`, ... are bound to the feature's inputs: a part body becomes its
//! exact B-rep distance, another implicit feature is taken in as its
//! expression. The built-in generators (Shell, Offset, TPMS Fill, Boolean)
//! only write the expression; a Graph feature holds any expression.
//!
//! The update makes the expression and a preview mesh (Surface Nets): the
//! body is drawn, picked, measured, clashed and exported by those
//! triangles; it has no B-rep. A [`MeshConversion`] (`Convert to Mesh`)
//! meshes an implicit body again at export quality (dual contouring with
//! sharp features) to a tolerance, and checks the result is a closed
//! 2-manifold. Bake copies a result into a static mesh feature.
//!
//! Names: a result is one body named by its feature (the generator), never
//! by the order of its triangles; a mesh is picked as a whole.

use crate::body::{Body, Detail, Failure};
use crate::build::Build;
use crate::doc::{Document, FeatureId, FeatureKind};
pub use crate::surface_texture::{StoredImage, SurfaceMap, SurfacePattern, TextureMap};
use glam::DVec3;
use kangal_implicit::{DistanceLeaf, Graph, Limits, MeshError, NodeId, Tape};
use kangal_mesh::{MeshBody, Quality, Topology};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::Arc;

mod again;
mod beams;
mod convert;
mod expression;
mod graph_text;
mod grid_mesh;
pub(crate) mod grids;
pub(crate) mod infill;
pub(crate) mod last;
mod leaves;
mod patterns;
mod placement;
mod rule;
mod share;
mod support;

pub use again::again;
pub(crate) use again::{stand_in, UNBOUND};
pub use beams::beams;
pub use convert::{convert, convert_draft, MeshConversion, MeshMethod};
pub(crate) use expression::{made_from, Expression};
pub use graph_text::read_graph_text;
pub use grid_mesh::{MeshInput, Report as MeshReport, HOLES, PIECES, USUAL_PIECES};
pub use grids::{
    grid_leaf_name, kept as kept_grid, mesh_report, voxel, GridBytes, GridKind, GridOrigin,
    StoreError, StoredGrid, MAX_BYTES as MAX_GRID_BYTES, SMOOTH,
};
pub use infill::{InfillPattern, DENSITY, NEAR, SKINS, TURN, WALL_NEAR};
use leaves::{derived, faces_leaf, input, keep_leaves, skin_faces, Input, Slot};
pub use patterns::{FieldOp, Grade, Grading, KeepOut, Lattice, Tpms, DEFAULT_SLEEVE};
use placement::PLACED;
pub use placement::PLACEMENT;
pub use rule::{
    strut_counts, Ends, Kept as KeptStruts, BRIDGE, ENDS, FLAT, LEAST_ROUND, ONE_SIDE, ROUND,
    ROUND_EVEN, SHARE,
};
pub use share::{fill_share, Share as FillShare};
pub use support::{body_marks, SupportForm, SupportMark, SupportRecipe, SupportSpot};

/// The surface cells a preview may have before it is made coarser.
pub const PREVIEW_MAX_CELLS: usize = 1_500_000;
/// How often a preview is made twice as coarse before it gives up.
pub(crate) const COARSEN_STEPS: usize = 4;
/// The surface cells of a dialog's quick preview (a draft): a dialog
/// meshes at most this many while its values change, coarser when the
/// feature's own cell would need more, and the full mesh is made on OK.
/// The search stops at the limit before any vertex is placed, so a cell
/// that is too fine costs a fraction of a second.
pub const DRAFT_MAX_CELLS: usize = 40_000;
/// How often a draft is made twice as coarse before it gives up.
const DRAFT_STEPS: usize = 10;

/// What wrote the expression.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Generator {
    /// A wall of `Thickness` inside the boundary of the input grown by
    /// `Offset`.
    Shell,
    /// The input grown by `Offset` (shrunk when negative).
    Offset,
    /// A TPMS of `Cell` and `Wall` inside the input, with a skin of
    /// `Skin` when that parameter is there.
    TpmsFill(Tpms),
    /// The two inputs combined; blended by `Blend` when that parameter is
    /// there.
    Boolean(FieldOp),
    /// A beam lattice of `Cell` and strut `Radius` inside the input, its nodes
    /// blended by `Blend` and with a skin of `Skin` when those are over 0.
    LatticeFill(Lattice),
    /// An expression written by hand (or by a node graph): kept as it is.
    Graph,
    /// A texture on faces of the input (`grading.faces`; none: all of it)
    /// moving its surface by up to `Depth` ([`crate::surface_texture`]).
    SurfaceTexture(SurfacePattern),
    /// Voronoi walls of `Wall` between seeded points one per cube of
    /// `Cell` inside the input, with a skin of `Skin`.
    VoronoiFill,
    /// The input sampled into voxels of side `Voxel` that hold distances up to
    /// `Band` from the surface (0: four voxels), or the first of
    /// [`ImplicitBody::grids`] when the feature keeps one.
    VoxelGrid,
}

/// A named number of the expression.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Param {
    pub name: String,
    pub value: f64,
}

/// A Generative Texture feature: an implicit body.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ImplicitBody {
    pub generator: Generator,
    /// The features bound to the leaves `in0`, `in1`, ...: part bodies
    /// (their B-rep) or other implicit features (their expression).
    #[serde(default)]
    pub inputs: Vec<FeatureId>,
    #[serde(default)]
    pub params: Vec<Param>,
    /// The expression: `kangal-implicit` JSON (with parameter
    /// references).
    pub graph: String,
    /// The preview's cell size in mm; 0 chooses one from the parameters.
    #[serde(default)]
    pub cell: f64,
    /// How a fill's wall or strut radius and its cell change over the part;
    /// constant when absent.
    #[serde(default, skip_serializing_if = "Grading::is_constant")]
    pub grading: Grading,
    /// What a fill keeps solid; nothing when absent.
    #[serde(default, skip_serializing_if = "KeepOut::is_empty")]
    pub keep_out: KeepOut,
    /// A surface texture's mapping and image; the default when absent.
    #[serde(default, skip_serializing_if = "SurfaceMap::is_default")]
    pub surface: SurfaceMap,
    /// Voxel grids kept in the part, the leaves `grid0`, `grid1`, ... of the
    /// expression.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub grids: Vec<StoredGrid>,
    /// Where the grids were worked out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<GridOrigin>,
    /// How the grid was made when it is supports for the printer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub support: Option<SupportRecipe>,
}

/// The leaf of the faces a `Faces` grade measures from.
pub const FACES_LEAF: &str = "faces0";
/// The leaf of the keep-out faces (the distance from them).
pub const KEEP_FACES_LEAF: &str = "keepf";

/// The leaf of the faces that have a skin (the distance from them), when some
/// are open.
pub const SKIN_FACES_LEAF: &str = "skinf";

/// The name of the leaf bound to keep-out body `i` (its signed distance).
pub fn keep_leaf_name(i: usize) -> String {
    format!("keep{i}")
}

/// The parameters of a grading the update derives from the input (not
/// the feature's): the grading direction, the start point (the input's
/// lowest point along it) and the input's length along it.
pub const DERIVED: [&str; 7] = ["@dx", "@dy", "@dz", "@ox", "@oy", "@oz", "@length"];

/// The fill's nodes after the inside of input 0 (`nodes[0]`) and the
/// filling (last): their intersection, a skin of `Skin` when `skin`, and
/// the keep-out sleeves when `keep` is not empty.
///
/// With a keep-out, the
/// sleeves (`keepf`: the band within `Sleeve` of the faces; `keep0`, ...:
/// each body grown by `Sleeve`) are joined, cut to the inside of the
/// input, and joined to the skin before the filling: the root stays
/// `union(filling, rest)`, so a lattice's beams still find their skin.
fn fill(mut nodes: Vec<Value>, skin: bool, keep: &KeepOut) -> Vec<Value> {
    let at = |nodes: &mut Vec<Value>, v: Value| {
        nodes.push(v);
        nodes.len() - 1
    };
    let inner = nodes.len() - 1;
    let clipped = at(
        &mut nodes,
        json!({"op": "intersection@1", "a": inner, "b": 0}),
    );
    let mut rest = Vec::new();
    if skin && keep.open.is_empty() {
        rest.push(at(
            &mut nodes,
            json!({"op": "shell@1", "a": 0, "thickness": p("Skin")}),
        ));
    } else if skin {
        // A skin at the other faces only.
        let faces = at(&mut nodes, json!({"op": "leaf@1", "name": SKIN_FACES_LEAF}));
        let near = at(
            &mut nodes,
            json!({"op": "offset@1", "a": faces, "distance": p("Skin")}),
        );
        rest.push(at(
            &mut nodes,
            json!({"op": "intersection@1", "a": near, "b": 0}),
        ));
    }
    if keep.holds() {
        let mut bands = Vec::new();
        let mut band = |nodes: &mut Vec<Value>, leaf: String| {
            let l = at(nodes, json!({"op": "leaf@1", "name": leaf}));
            bands.push(at(
                nodes,
                json!({"op": "offset@1", "a": l, "distance": p("Sleeve")}),
            ));
        };
        if !keep.faces.is_empty() {
            band(&mut nodes, KEEP_FACES_LEAF.to_string());
        }
        for i in 0..keep.bodies.len() {
            band(&mut nodes, keep_leaf_name(i));
        }
        let mut joined = bands[0];
        for &b in &bands[1..] {
            joined = at(&mut nodes, json!({"op": "union@1", "a": joined, "b": b}));
        }
        rest.push(at(
            &mut nodes,
            json!({"op": "intersection@1", "a": joined, "b": 0}),
        ));
    }
    let mut other = None;
    for r in rest {
        other = Some(match other {
            None => r,
            Some(o) => at(&mut nodes, json!({"op": "union@1", "a": o, "b": r})),
        });
    }
    if let Some(o) = other {
        nodes.push(json!({"op": "union@1", "a": clipped, "b": o}));
    }
    nodes
}

/// The name of the leaf bound to input `i`.
pub fn leaf_name(i: usize) -> String {
    format!("in{i}")
}

pub fn p(name: &str) -> Value {
    json!({ "param": name })
}

fn document(nodes: Vec<Value>) -> String {
    let root = nodes.len() - 1;
    json!({"format": "kangal-implicit", "version": 1, "root": root, "nodes": nodes}).to_string()
}

impl ImplicitBody {
    pub fn with(generator: Generator, inputs: Vec<FeatureId>, params: &[(&str, f64)]) -> Self {
        let mut b = ImplicitBody {
            generator,
            inputs,
            params: params
                .iter()
                .map(|(n, v)| Param {
                    name: (*n).to_string(),
                    value: *v,
                })
                .collect(),
            graph: String::new(),
            cell: 0.0,
            grading: Grading::default(),
            keep_out: KeepOut::default(),
            surface: SurfaceMap::default(),
            grids: Vec::new(),
            origin: None,
            support: None,
        };
        b.regenerate();
        b
    }

    /// A wall of `thickness` inside the boundary of `input`.
    pub fn shell(input: Option<FeatureId>, thickness: f64) -> Self {
        Self::with(
            Generator::Shell,
            input.into_iter().collect(),
            &[("Thickness", thickness), ("Offset", 0.0)],
        )
    }

    /// `input` grown by `distance`.
    pub fn offset(input: Option<FeatureId>, distance: f64) -> Self {
        Self::with(
            Generator::Offset,
            input.into_iter().collect(),
            &[("Offset", distance)],
        )
    }

    /// A TPMS of `cell` and `wall` inside `input`, with a skin of `skin`
    /// (none when 0).
    pub fn tpms_fill(
        tpms: Tpms,
        input: Option<FeatureId>,
        cell: f64,
        wall: f64,
        skin: f64,
    ) -> Self {
        Self::with(
            Generator::TpmsFill(tpms),
            input.into_iter().collect(),
            &[("Cell", cell), ("Wall", wall), ("Skin", skin)],
        )
    }

    /// A beam lattice of `cell` and strut `radius` inside `input`, its
    /// nodes blended by `blend` and with a skin of `skin` (none when 0).
    pub fn lattice_fill(
        lattice: Lattice,
        input: Option<FeatureId>,
        cell: f64,
        radius: f64,
        blend: f64,
        skin: f64,
    ) -> Self {
        Self::with(
            Generator::LatticeFill(lattice),
            input.into_iter().collect(),
            &[
                ("Cell", cell),
                ("Radius", radius),
                ("Blend", blend),
                ("Skin", skin),
            ],
        )
    }

    /// The parameters a grading needs that the feature lacks are added
    /// (the end value as the start's, a range of 10 mm), and the
    /// expression written again. Parameters a grading no longer reads stay
    /// (a formula may name them).
    pub fn set_grading(&mut self, grading: Grading) {
        self.grading = grading;
        let first = self.first_name();
        let add = |b: &mut ImplicitBody, name: &str, like: &str| {
            if b.param(name).is_none() {
                let value = b.param(like).unwrap_or(1.0);
                b.params.push(Param {
                    name: name.to_string(),
                    value,
                });
            }
        };
        match self.grading.thickness {
            Grade::Constant => {}
            Grade::Stored => add(self, &format!("{first}Most"), first),
            Grade::Linear => add(self, &format!("{first}End"), first),
            Grade::Faces => {
                add(self, &format!("{first}Far"), first);
                if self.param("Range").is_none() {
                    self.params.push(Param {
                        name: "Range".into(),
                        value: 10.0,
                    });
                }
            }
        }
        if self.grading.cell == Grade::Linear {
            add(self, "CellEnd", "Cell");
        }
        self.regenerate();
    }

    /// Sets what the fill keeps solid; the parameter `Sleeve` is added
    /// ([`DEFAULT_SLEEVE`]) when the feature has none, and the expression
    /// written again. An empty keep-out leaves `Sleeve` (a formula may name
    /// it).
    pub fn set_keep_out(&mut self, keep: KeepOut) {
        self.keep_out = keep;
        if self.keep_out.holds() && self.param("Sleeve").is_none() {
            self.params.push(Param {
                name: "Sleeve".into(),
                value: DEFAULT_SLEEVE,
            });
        }
        self.regenerate();
    }

    /// Does the generator have keep-out zones (the fills)?
    pub fn keeps_out(&self) -> bool {
        matches!(
            self.generator,
            Generator::TpmsFill(_) | Generator::LatticeFill(_) | Generator::VoronoiFill
        ) || self.infill_pattern().is_some()
    }

    /// The bodies it reads whole: its inputs, its keep-out bodies and the one
    /// it holds up as supports.
    pub fn whole_bodies(&self) -> Vec<FeatureId> {
        self.inputs
            .iter()
            .chain(&self.keep_out.bodies)
            .copied()
            // Whether it has changed since is asked of the finished body.
            .chain(self.support.iter().map(|s| s.body))
            .collect()
    }

    /// The parameter a grading changes: the TPMS wall or the strut
    /// radius.
    pub fn first_name(&self) -> &'static str {
        match self.generator {
            Generator::LatticeFill(_) => "Radius",
            _ => "Wall",
        }
    }

    /// `a op b`, blended by `blend` (none when 0).
    pub fn boolean(op: FieldOp, a: Option<FeatureId>, b: Option<FeatureId>, blend: f64) -> Self {
        let mut inputs = Vec::new();
        inputs.extend(a);
        inputs.extend(b);
        Self::with(Generator::Boolean(op), inputs, &[("Blend", blend)])
    }

    /// Any expression, with its parameters.
    pub fn graph(graph: String, inputs: Vec<FeatureId>, params: Vec<Param>) -> Self {
        ImplicitBody {
            generator: Generator::Graph,
            inputs,
            params,
            graph,
            cell: 0.0,
            grading: Grading::default(),
            keep_out: KeepOut::default(),
            surface: SurfaceMap::default(),
            grids: Vec::new(),
            origin: None,
            support: None,
        }
    }

    /// The tree's base name of the feature.
    pub fn base_name(&self) -> &'static str {
        match self.generator {
            Generator::Shell => "Shell Field",
            Generator::Offset => "Offset Field",
            Generator::TpmsFill(_) => "TPMS Fill",
            Generator::LatticeFill(_) => "Lattice Fill",
            Generator::Boolean(_) => "Field Boolean",
            Generator::Graph if self.infill_pattern().is_some() => "Infill",
            Generator::Graph => "Implicit",
            Generator::SurfaceTexture(SurfacePattern::Image) => "Image Texture",
            Generator::SurfaceTexture(_) => "Surface Texture",
            Generator::VoronoiFill => "Voronoi Fill",
            Generator::VoxelGrid if self.support.is_some() => "Supports",
            Generator::VoxelGrid => "Voxel Grid",
        }
    }

    pub fn param(&self, name: &str) -> Option<f64> {
        self.params.iter().find(|p| p.name == name).map(|p| p.value)
    }

    /// Sets parameter `name`; false when the feature has none of that name.
    pub fn set_param(&mut self, name: &str, value: f64) -> bool {
        match self.params.iter_mut().find(|p| p.name == name) {
            Some(p) => {
                p.value = value;
                true
            }
            None => false,
        }
    }

    /// Writes the expression again from the generator and the parameters
    /// (a Graph keeps its own). A skin or blend of 0 leaves the node out.
    pub fn regenerate(&mut self) {
        let get = |n: &str| self.param(n).unwrap_or(0.0);
        let leaf = |i: usize| json!({"op": "leaf@1", "name": leaf_name(i)});
        let nodes = match self.generator {
            Generator::Graph => {
                if let Some(pattern) = self.infill_pattern() {
                    self.set_infill(pattern);
                }
                return;
            }
            Generator::Shell => vec![
                leaf(0),
                json!({"op": "offset@1", "a": 0, "distance": p("Offset")}),
                json!({"op": "shell@1", "a": 1, "thickness": p("Thickness")}),
            ],
            Generator::Offset => vec![
                leaf(0),
                json!({"op": "offset@1", "a": 0, "distance": p("Offset")}),
            ],
            Generator::TpmsFill(_) | Generator::LatticeFill(_) | Generator::VoronoiFill => fill(
                self.cells().unwrap_or_default(),
                get("Skin") > 0.0,
                &self.keep_out,
            ),
            Generator::SurfaceTexture(pattern) => crate::surface_texture::texture_nodes(pattern),
            Generator::VoxelGrid => {
                vec![json!({"op": "leaf@1", "name": grid_leaf_name(0)})]
            }
            Generator::Boolean(op) => {
                let blend = get("Blend") > 0.0;
                let node = match (op, blend) {
                    (FieldOp::Union, false) => json!({"op": "union@1", "a": 0, "b": 1}),
                    (FieldOp::Union, true) => {
                        json!({"op": "smooth_union@1", "a": 0, "b": 1, "radius": p("Blend")})
                    }
                    (FieldOp::Subtract, false) => json!({"op": "difference@1", "a": 0, "b": 1}),
                    (FieldOp::Subtract, true) => {
                        json!({"op": "smooth_difference@1", "a": 0, "b": 1, "radius": p("Blend")})
                    }
                    // No smooth intersection op: a blend is ignored.
                    (FieldOp::Intersect, _) => json!({"op": "intersection@1", "a": 0, "b": 1}),
                };
                vec![leaf(0), leaf(1), node]
            }
        };
        self.graph = document(nodes);
    }

    /// The cells of a fill, before they are cut to the body: the body is the
    /// first node, they are the last.
    fn cells(&self) -> Option<Vec<Value>> {
        if let Some(nodes) = self.ruled_cells() {
            return Some(nodes);
        }
        let leaf = json!({"op": "leaf@1", "name": leaf_name(0)});
        match self.generator {
            Generator::TpmsFill(t) if self.grading.is_constant() => {
                let mut nodes = vec![
                    leaf,
                    json!({"op": t.op(), "cell": p("Cell"), "thickness": p("Wall")}),
                ];
                self.place(&mut nodes);
                Some(nodes)
            }
            Generator::TpmsFill(t) => {
                let mut nodes = vec![leaf];
                let wall = self.graded(&mut nodes, "Wall");
                let wall = self.unplace(&mut nodes, wall);
                let line = self.cell_line();
                let end = match self.grading.cell {
                    Grade::Linear => p("CellEnd"),
                    _ => p("Cell"),
                };
                nodes.push(json!({
                    "op": "tpms_graded@1",
                    "type": t.name(),
                    "cell": [p("Cell"), end],
                    "origin": [p(line[3]), p(line[4]), p(line[5])],
                    "dir": [p(line[0]), p(line[1]), p(line[2])],
                    "length": p(DERIVED[6]),
                    "thickness": wall,
                }));
                self.place(&mut nodes);
                Some(nodes)
            }
            Generator::LatticeFill(l) => {
                let mut nodes = vec![leaf];
                let radius = self.graded(&mut nodes, "Radius");
                let radius = self.unplace(&mut nodes, radius);
                nodes.push(json!({
                    "op": "lattice@1",
                    "type": l.kind().name(),
                    "cell": p("Cell"),
                    "radius": radius,
                    "blend": p("Blend"),
                }));
                self.place(&mut nodes);
                Some(nodes)
            }
            Generator::VoronoiFill => Some(vec![
                leaf,
                json!({"op": "leaf@1", "name": crate::surface_texture::VORONOI_LEAF}),
            ]),
            _ => None,
        }
    }

    /// Writes the nodes of the graded value `name` (`Wall`, `Radius`) and
    /// returns its node's index: a constant, a ramp along the grading
    /// direction over the input's extent, or a ramp of the distance from
    /// the selected faces (leaf `faces0`).
    fn graded(&self, nodes: &mut Vec<Value>, name: &str) -> usize {
        let at = |nodes: &mut Vec<Value>, v: Value| {
            nodes.push(v);
            nodes.len() - 1
        };
        let (along, end, range) = match self.grading.thickness {
            Grade::Constant => return at(nodes, json!({"op": "const@1", "value": p(name)})),
            Grade::Stored => {
                let sizes = at(nodes, json!({"op": "leaf@1", "name": grid_leaf_name(0)}));
                let most = p(&format!("{name}Most"));
                return at(
                    nodes,
                    json!({"op": "clamp@1", "a": sizes, "lo": p(name), "hi": most}),
                );
            }
            Grade::Linear => {
                let axis = at(
                    nodes,
                    json!({"op": "axis@1",
                        "origin": [p(DERIVED[3]), p(DERIVED[4]), p(DERIVED[5])],
                        "dir": [p(DERIVED[0]), p(DERIVED[1]), p(DERIVED[2])]}),
                );
                (axis, format!("{name}End"), p(DERIVED[6]))
            }
            Grade::Faces => {
                let faces = at(nodes, json!({"op": "leaf@1", "name": FACES_LEAF}));
                let d = at(nodes, json!({"op": "distance@1", "a": faces}));
                (d, format!("{name}Far"), p("Range"))
            }
        };
        // Clamped first, so equal end values are no empty range.
        let c = at(
            nodes,
            json!({"op": "clamp@1", "a": along, "lo": 0.0, "hi": range.clone()}),
        );
        at(
            nodes,
            json!({"op": "remap@1", "a": c, "from": [0.0, range], "to": [p(name), p(&end)]}),
        )
    }

    /// The inputs the generator needs, for the dialogs' checks.
    pub fn needed_inputs(&self) -> usize {
        match self.generator {
            Generator::Boolean(_) => 2,
            Generator::Graph => usize::from(self.infill_pattern().is_some()),
            Generator::VoxelGrid => usize::from(self.grids.is_empty()),
            _ => 1,
        }
    }

    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        self.inputs.iter().copied()
    }

    pub fn references_mut(&mut self) -> impl Iterator<Item = &mut FeatureId> + '_ {
        self.inputs.iter_mut()
    }

    /// Every feature it reads: the inputs, the grading direction's
    /// features, the features that named the grading and keep-out faces,
    /// and the keep-out bodies.
    pub fn dependencies(&self) -> Vec<FeatureId> {
        let mut ids: Vec<FeatureId> = self.inputs.clone();
        if let Some(r) = &self.grading.direction {
            ids.extend(r.features());
        }
        let faces = self.grading.faces.iter().chain(&self.keep_out.faces);
        for f in faces.chain(&self.keep_out.open) {
            ids.push(f.feature);
            ids.extend(f.instance.map(|i| i.of));
        }
        ids.extend(&self.keep_out.bodies);
        // Not the features of the faces marked: a mark whose face is gone is
        // told in the window and kept.
        ids.extend(self.support.iter().map(|s| s.body));
        ids
    }

    /// The preview's cell size: given, or half the thinnest wall the
    /// parameters name, or a hundredth of the box's diagonal.
    /// The preview's cell: the one set, else half the thinnest wall (the
    /// thinnest of the Thickness, Wall and Skin parameters and of the
    /// features the expression knows of, `graph_thin`) when that is finer
    /// than a hundredth of the diagonal, else that hundredth.
    fn preview_cell(&self, lo: DVec3, hi: DVec3, graph_thin: Option<f64>) -> f64 {
        if self.cell > 0.0 {
            return self.cell;
        }
        let diag = (hi - lo).length() / 100.0;
        if let Some(cell) = crate::surface_texture::texture_preview_cell(self, diag) {
            return cell;
        }
        if self.generator == Generator::VoxelGrid {
            // A mesh as fine as the voxels, not finer.
            return self.param("Voxel").unwrap_or(diag).max(diag / 3.0);
        }
        let thin = thinnest_wall(&self.params, graph_thin);
        // A wall only makes it finer: a ball is meshed as finely as a box.
        let cell = thin.map_or(diag, |t| (0.5 * t).min(diag));
        // Never finer than a 2000th of the diagonal (a typo of 0.0001).
        cell.max(diag / 20.0).max(1e-4)
    }
}

/// The thinnest wall of a feature: its Thickness, Wall and Skin parameters
/// (with a graded wall's other end), twice its strut radii, and what the
/// expression knows of ([`Graph::thinnest`]).
fn thinnest_wall(params: &[Param], graph_thin: Option<f64>) -> Option<f64> {
    // A size read from a field is never under the feature's first value.
    const WALLS: [&str; 9] = [
        "Thickness",
        "Wall",
        "WallEnd",
        "WallFar",
        "Skin",
        infill::WALL_NEAR,
        infill::SKINS[0],
        infill::SKINS[1],
        infill::SKINS[2],
    ];
    const RADII: [&str; 3] = ["Radius", "RadiusEnd", "RadiusFar"];
    let thin = params
        .iter()
        .filter_map(|p| {
            let name = p.name.as_str();
            if WALLS.contains(&name) {
                Some(p.value)
            } else {
                RADII.contains(&name).then_some(2.0 * p.value)
            }
        })
        .chain(graph_thin)
        .filter(|v| v.is_finite() && *v > 0.0)
        .fold(f64::INFINITY, f64::min);
    thin.is_finite().then_some(thin)
}

/// What an implicit feature's update made.
#[derive(Clone, Debug)]
pub struct Made {
    /// The expression, its leaves bound.
    pub graph: Graph,
    pub root: NodeId,
    /// A box holding the inside.
    pub bounds: (DVec3, DVec3),
    /// The preview (or, for a conversion, export) mesh.
    pub mesh: Arc<MeshBody>,
    /// The mesh's topology as it is written (f32 corners welded by their
    /// bits, as an STL reader does): what an exported file is.
    pub topology: Topology,
    /// The cell size the mesh was made with.
    pub cell: f64,
    /// The thinnest wall the feature knows of, when its preview's cell is
    /// more than half of it: the preview may lose or break that wall
    /// (`warn_gt_coarse_walls`).
    pub coarse_for: Option<f64>,
    /// The largest distance of the mesh from the surface measured.
    pub deviation: f64,
    /// The generator's parameters as they were (for reports).
    pub params: Vec<Param>,
    /// Warnings of the expression (a shell of a field): developer English.
    pub warnings: Vec<String>,
    /// Classic features changed it (texture_ops.rs): a lattice in it is not
    /// written as beams (they would cross the bores).
    pub chained: bool,
    /// Its mesh is all it is: a mesh boolean made it, `graph` is not its
    /// shape (an input or a conversion refuses it, `err_gt_mesh_input`).
    pub mesh_only: bool,
    /// The B-rep bodies behind the expression's leaves: what Convert to
    /// Solid rebuilds exact faces from (texture_solid.rs).
    pub sources: Vec<LeafSource>,
    /// It comes from a file, without its expression: `graph` is a box that
    /// stands for it, and `sources` is empty (`again`, build/bound.rs).
    pub unbound: bool,
}

/// A leaf of an expression that is the signed distance of a B-rep body.
#[derive(Clone, Debug)]
pub struct LeafSource {
    /// The leaf, by the address of its shared value ([`leaf_key`]).
    pub leaf: usize,
    pub body: Arc<Body>,
}

/// The key of a leaf in [`LeafSource::leaf`]: the address of the value
/// the graph shares (a graph keeps its leaves' `Arc`s when it is imported
/// or copied).
pub fn leaf_key<T: ?Sized>(leaf: &Arc<T>) -> usize {
    Arc::as_ptr(leaf) as *const () as usize
}

impl Made {
    /// The display mesh: every triangle as face 0 (picked as a whole).
    pub fn display(&self) -> kangal_kernel::geom::Mesh {
        display(&self.mesh)
    }

    pub fn volume(&self) -> f64 {
        self.mesh.volume()
    }
}

/// A mesh body as the kernel's display mesh (one face).
pub fn display(mesh: &MeshBody) -> kangal_kernel::geom::Mesh {
    let mut out = kangal_kernel::geom::Mesh::default();
    for t in &mesh.triangles {
        if let Some([a, b, c]) = mesh.corners(t) {
            out.push_tri(a, b, c, 0);
        }
    }
    out
}

pub fn raw(key: &'static str, text: impl Into<String>) -> Failure {
    Failure {
        key,
        detail: Some(Detail::raw(text)),
    }
}

pub(crate) fn mesh_failure(e: MeshError) -> Failure {
    match e {
        MeshError::TooManyCells { .. } | MeshError::TooManyNodes { .. } => {
            raw("err_gt_too_fine", e.to_string())
        }
        e => raw("err_gt_mesh", e.to_string()),
    }
}

/// The implicit result of `feature` made so far in this update.
pub fn made_of(out: &Build, feature: FeatureId) -> Option<Arc<Made>> {
    out.implicit
        .iter()
        .find(|(f, _)| *f == feature)
        .map(|(_, m)| m.clone())
}

/// The expression of `data` with its leaves bound, and its box.
pub fn expression(
    doc: &Document,
    out: &Build,
    data: &ImplicitBody,
    body: &dyn Fn(FeatureId) -> Option<Arc<Body>>,
) -> Result<(Graph, NodeId, (DVec3, DVec3)), Failure> {
    expression_sourced(doc, out, data, body).map(|(g, root, bounds, _)| (g, root, bounds))
}

type Sourced = (Graph, NodeId, (DVec3, DVec3), Vec<LeafSource>);

/// [`expression`] with the B-rep bodies behind its leaves.
fn expression_sourced(
    doc: &Document,
    out: &Build,
    data: &ImplicitBody,
    body: &dyn Fn(FeatureId) -> Option<Arc<Body>>,
) -> Result<Sourced, Failure> {
    if data.inputs.len() < data.needed_inputs() {
        return Err("err_gt_missing".into());
    }
    // What an infill or a rule is made of follows from values a formula may
    // have set.
    let settled = share::settled(doc, out, data, body)?;
    let data = settled.as_ref().unwrap_or(data);
    let inputs: Vec<Input> = data
        .inputs
        .iter()
        .enumerate()
        .map(|(i, &f)| input(doc, out, body, i, f, data.samples()))
        .collect::<Result<_, _>>()?;
    let faces = faces_leaf(data, inputs.first())?;
    let (keep_faces, keep_bodies, keep_sources) = keep_leaves(data, inputs.first(), body)?;
    let texture = match data.generator {
        Generator::SurfaceTexture(pattern) => Some(crate::surface_texture::texture_leaf(
            doc,
            out,
            data,
            pattern,
            match inputs.first() {
                Some(Input::Leaf(l, b)) => Some((l.shared(), b)),
                _ => None,
            },
            match inputs.first() {
                Some(Input::Field(m)) => Some(m.bounds),
                _ => None,
            },
        )?),
        _ => None,
    };
    let voronoi = if data.graph.contains(crate::surface_texture::VORONOI_LEAF) {
        Some(crate::surface_texture::voronoi_leaf(data)?)
    } else {
        None
    };
    let skin_faces = skin_faces(data, inputs.first())?;
    let grids = grids::grid_leaves(data, inputs.first())?;
    let mut sources = keep_sources;
    // A sampled body has no exact faces any more.
    for i in inputs.iter().filter(|_| !data.samples()) {
        match i {
            Input::Leaf(l, b) => sources.push(LeafSource {
                leaf: leaf_key(l),
                body: b.clone(),
            }),
            Input::Field(m) => sources.extend(m.sources.iter().cloned()),
            Input::Mesh(_) => {}
        }
    }
    let reads = ["\"@", "\"infill", "\"cells:"];
    let derived = if reads.iter().any(|name| data.graph.contains(name)) {
        derived(doc, out, data, inputs.first())?
    } else {
        [0.0; 7]
    };
    let [dx, dy, dz, ox, oy, oz, _] = derived;
    let infill = infill::leaves(data, inputs.first(), DVec3::new(dx, dy, dz))?;
    let cells = rule::cells_leaf(doc, out, data, inputs.first(), DVec3::new(dx, dy, dz))?;
    let resolve = |name: &str| -> Option<Arc<dyn DistanceLeaf>> {
        if let Some(leaf) = infill.get(name) {
            return Some(leaf);
        }
        if name == FACES_LEAF {
            return Some(faces.clone());
        }
        if name == KEEP_FACES_LEAF {
            return Some(keep_faces.clone());
        }
        if name == SKIN_FACES_LEAF {
            return Some(skin_faces.clone());
        }
        if name.starts_with(rule::CELLS_LEAF) {
            return cells.clone();
        }
        if name == crate::surface_texture::TEXTURE_LEAF {
            return texture.clone();
        }
        if name == crate::surface_texture::VORONOI_LEAF {
            return voronoi.clone();
        }
        if let Some(i) = name.strip_prefix("grid") {
            return grids.get(i.parse::<usize>().ok()?).cloned();
        }
        if let Some(i) = name.strip_prefix("keep") {
            return keep_bodies.get(i.parse::<usize>().ok()?).cloned();
        }
        let i: usize = name.strip_prefix("in")?.parse().ok()?;
        match inputs.get(i)? {
            Input::Leaf(l, _) => Some(l.clone()),
            Input::Field(_) => Some(Arc::new(Slot(name.to_string()))),
            Input::Mesh(_) => None,
        }
    };
    let placed = data.placed(DVec3::new(dx, dy, dz), DVec3::new(ox, oy, oz));
    let params = |name: &str| {
        data.param(name)
            .or_else(|| DERIVED.iter().position(|d| *d == name).map(|i| derived[i]))
            .or_else(|| PLACED.iter().position(|d| *d == name).map(|i| placed[i]))
            .or_else(|| data.infill_param(name, DVec3::new(dx, dy, dz)))
    };
    let (g, root) = Graph::from_json_with_params(&data.graph, &resolve, &params)
        .map_err(|e| raw("err_gt_graph", e.to_string()))?;
    // Implicit inputs are taken in as their expressions.
    let (g, root) = if inputs.iter().any(|i| matches!(i, Input::Field(_))) {
        let swap = |leaf: &Arc<dyn DistanceLeaf>| -> Option<(&Graph, NodeId)> {
            let i: usize = leaf.name().strip_prefix("in")?.parse().ok()?;
            match inputs.get(i)? {
                Input::Field(m) => Some((&m.graph, m.root)),
                Input::Leaf(..) | Input::Mesh(_) => None,
            }
        };
        let mut joined = Graph::new();
        let r = joined
            .import(&g, root, &swap)
            .map_err(|e| raw("err_gt_graph", e.to_string()))?;
        (joined, r)
    } else {
        (g, root)
    };
    let bounds = g
        .bounds(root)
        .ok_or_else(|| Failure::from("err_gt_unbounded"))?;
    grids::check_reach(&g, root)?;
    Ok((g, root, bounds, sources))
}

/// Meshes `tape` over `bounds` from `cell`, twice as coarse after each
/// try that needs more than `max_cells` surface cells, at most `steps`
/// times. Returns the mesh and the number of times it was made coarser.
pub(crate) fn mesh_within(
    tape: &Tape,
    bounds: (DVec3, DVec3),
    mut cell: f64,
    quality: Quality,
    max_cells: usize,
    steps: usize,
) -> Result<(kangal_mesh::Converted, usize), MeshError> {
    let limits = Limits {
        max_cells,
        ..Limits::default()
    };
    let mut tries = 0;
    // A draft starts at the cell a coarse count predicts, not with tries
    // that each search up to the limit.
    if steps == DRAFT_STEPS {
        let at_cell = predicted_cells(tape, bounds, cell);
        while tries < steps && at_cell / 4f64.powi(tries as i32) > 0.7 * max_cells as f64 {
            tries += 1;
            cell *= 2.0;
        }
    }
    loop {
        match kangal_mesh::convert(tape, bounds.0, bounds.1, cell, quality, limits.clone()) {
            Ok(c) => return Ok((c, tries)),
            Err(MeshError::TooManyCells { .. } | MeshError::TooManyNodes { .. })
                if tries < steps =>
            {
                tries += 1;
                cell *= 2.0;
            }
            Err(e) => return Err(e),
        }
    }
}

/// About how many surface cells meshing `bounds` at `cell` takes: counted
/// on a grid of about 48 cells along the longest side and scaled by the
/// area (a surface's cells go as the inverse square of the cell). 0 when
/// that grid is not coarser than `cell`, or the count fails.
fn predicted_cells(tape: &Tape, bounds: (DVec3, DVec3), cell: f64) -> f64 {
    let coarse = (bounds.1 - bounds.0).max_element() / 48.0;
    if !(coarse > 2.0 * cell) {
        return 0.0;
    }
    let pad = DVec3::splat(2.0 * coarse);
    let (lo, hi) = (bounds.0 - pad, bounds.1 + pad);
    let n = kangal_implicit::Grid::around(lo, hi, coarse)
        .ok()
        .and_then(|grid| {
            kangal_implicit::search::surface_cells_par(
                &tape.clipped(lo, hi),
                &grid,
                &Limits::default(),
            )
            .ok()
        })
        .map_or(0.0, |(cells, _)| cells.len() as f64);
    n * (coarse / cell).powi(2)
}

/// The note of a draft: made coarser than the feature's own mesh.
fn draft_note(cell: f64) -> Failure {
    raw(
        "warn_gt_draft",
        format!("cell {}", crate::command::number_text(cell, 3)),
    )
}

/// Updates an implicit feature: its expression and its preview mesh.
/// A preview too fine for [`PREVIEW_MAX_CELLS`] is made coarser, with the
/// warning `warn_gt_coarse` (the second value).
pub fn make(
    doc: &Document,
    out: &Build,
    data: &ImplicitBody,
    body: &dyn Fn(FeatureId) -> Option<Arc<Body>>,
) -> Result<(Made, Option<Failure>), Failure> {
    make_within(
        doc,
        out,
        data,
        body,
        PREVIEW_MAX_CELLS,
        COARSEN_STEPS,
        false,
    )
    .map(|(m, n, _)| {
        let of = data.support.as_ref().and_then(|s| body(s.body));
        (m, data.support_note(of.as_ref().map(|b| &b.solid)).or(n))
    })
}

/// What a dialog shows while its values change ([`DRAFT_MAX_CELLS`]):
/// the feature's preview when it is small enough, else a coarser one with
/// the note `warn_gt_draft` (the cell used). The third value says whether
/// it is a draft.
pub fn draft(
    doc: &Document,
    out: &Build,
    data: &ImplicitBody,
    body: &dyn Fn(FeatureId) -> Option<Arc<Body>>,
) -> Result<(Made, Option<Failure>, bool), Failure> {
    make_within(doc, out, data, body, DRAFT_MAX_CELLS, DRAFT_STEPS, true)
}

fn make_within(
    doc: &Document,
    out: &Build,
    data: &ImplicitBody,
    body: &dyn Fn(FeatureId) -> Option<Arc<Body>>,
    max_cells: usize,
    steps: usize,
    draft: bool,
) -> Result<(Made, Option<Failure>, bool), Failure> {
    // Once for all: with the wall that a share asks for.
    let settled = share::settled(doc, out, data, body)?;
    let data = settled.as_ref().unwrap_or(data);
    let (graph, root, bounds, sources) = expression_sourced(doc, out, data, body)?;
    let thin = thinnest_wall(&data.params, graph.thinnest(root));
    let cell = data.preview_cell(bounds.0, bounds.1, graph.thinnest(root));
    let e = Expression {
        graph,
        root,
        bounds,
        sources,
        params: data.params.clone(),
    };
    previewed(e, cell, thin, max_cells, steps, draft)
}

fn previewed(
    e: Expression,
    cell: f64,
    thin: Option<f64>,
    max_cells: usize,
    steps: usize,
    draft: bool,
) -> Result<(Made, Option<Failure>, bool), Failure> {
    let Expression {
        graph,
        root,
        bounds,
        sources,
        params,
    } = e;
    let tape = Tape::new(&graph, root).map_err(|e| raw("err_gt_graph", e.to_string()))?;
    let (converted, coarser) = mesh_within(&tape, bounds, cell, Quality::Preview, max_cells, steps)
        .map_err(mesh_failure)?;
    // A cell over half the thinnest wall may break the wall into pieces:
    // the preview is then not the part, and says so with both sizes.
    let coarse_for = thin.filter(|t| converted.cell > 0.5 * t * (1.0 + 1e-9));
    let mm = |v: f64| crate::command::number_text(v, 3);
    let note = match (coarse_for, coarser, draft) {
        (Some(t), _, _) => Some(raw(
            "warn_gt_coarse_walls",
            format!("cell {} mm, thinnest wall {} mm", mm(converted.cell), mm(t)),
        )),
        (None, 0, _) => None,
        (None, _, true) => Some(draft_note(converted.cell)),
        (None, _, false) => Some(raw(
            "warn_gt_coarse",
            format!("cell {}", mm(converted.cell)),
        )),
    };
    if converted.mesh.triangles.is_empty() {
        return Err("err_gt_empty".into());
    }
    let warnings = graph
        .warnings()
        .iter()
        .map(|w| w.message.to_string())
        .collect();
    Ok((
        Made {
            graph,
            root,
            bounds,
            mesh: Arc::new(converted.mesh),
            topology: converted.topology,
            cell: converted.cell,
            coarse_for,
            deviation: converted.deviation,
            params,
            warnings,
            chained: false,
            mesh_only: false,
            sources,
            unbound: false,
        },
        note,
        coarser > 0,
    ))
}

/// The update of an implicit or conversion feature: its body (no B-rep:
/// the shape is its mesh), a warning, and the result.
pub fn step(
    doc: &Document,
    out: &Build,
    kind: &FeatureKind,
    body: &dyn Fn(FeatureId) -> Option<Arc<Body>>,
) -> Option<Result<(Made, Option<Failure>), Failure>> {
    Some(match kind {
        FeatureKind::Implicit(x) => make(doc, out, x, body),
        FeatureKind::MeshConversion(x) => convert(out, x),
        _ => return None,
    })
}

/// A static copy of a result as a mesh feature (Bake): the mesh shown,
/// in mm.
pub fn bake(mesh: &MeshBody, source: &str) -> crate::import::MeshBody {
    crate::import::MeshBody {
        unit: Default::default(),
        source: format!("Bake of {source}"),
        mesh: crate::import::mesh::MeshData {
            vertices: mesh.positions.clone(),
            triangles: mesh.triangles.clone(),
        }
        .into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn templates_read_back_with_their_parameters() {
        for t in Tpms::ALL {
            let b = ImplicitBody::tpms_fill(t, Some(FeatureId(1)), 8.0, 1.0, 2.0);
            assert!(b.graph.contains("\"param\":\"Cell\""), "{}", b.graph);
            assert!(b.graph.contains(t.op()));
            assert_eq!(b.base_name(), "TPMS Fill");
        }
        let no_skin = ImplicitBody::tpms_fill(Tpms::Gyroid, Some(FeatureId(1)), 8.0, 1.0, 0.0);
        assert!(!no_skin.graph.contains("Skin"), "a skin of 0 is no node");
        let mut b = ImplicitBody::shell(Some(FeatureId(1)), 2.0);
        assert!(b.set_param("Thickness", 3.0));
        assert!(!b.set_param("Nope", 3.0));
        assert_eq!(b.param("Thickness"), Some(3.0));
        // The graph reads with any leaf: the parameters resolve.
        let leaf = |name: &str| -> Option<Arc<dyn DistanceLeaf>> {
            Some(Arc::new(Slot(name.to_string())))
        };
        for d in [
            b.clone(),
            ImplicitBody::offset(Some(FeatureId(1)), 1.0),
            ImplicitBody::boolean(
                FieldOp::Subtract,
                Some(FeatureId(1)),
                Some(FeatureId(2)),
                1.5,
            ),
            ImplicitBody::boolean(
                FieldOp::Intersect,
                Some(FeatureId(1)),
                Some(FeatureId(2)),
                0.0,
            ),
        ] {
            let params = |n: &str| d.param(n);
            Graph::from_json_with_params(&d.graph, &leaf, &params)
                .unwrap_or_else(|e| panic!("{:?}: {e}", d.generator));
        }
    }

    #[test]
    fn a_bad_parameter_is_said_in_words() {
        let mut b = ImplicitBody::shell(Some(FeatureId(1)), 2.0);
        b.set_param("Thickness", -1.0);
        let leaf = |name: &str| -> Option<Arc<dyn DistanceLeaf>> {
            Some(Arc::new(Slot(name.to_string())))
        };
        let params = |n: &str| b.param(n);
        let e = Graph::from_json_with_params(&b.graph, &leaf, &params).unwrap_err();
        assert!(e.to_string().contains("shell thickness"), "{e}");
    }
}
