// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fields and meshes on Artisan wires (docs/design/artisan-core.md §20).
//!
//! A field is an `kangal-implicit` expression with its leaves bound, as the
//! Generative Texture features make it; a mesh is the triangles of one. A
//! body on a field input is read as the distance from its surface, so a fill
//! is wired straight to a box.

use crate::artisan_geometry::Shape;
use crate::artisan_part::face_name;
use crate::artisan_texture::UNNAMED;
use crate::body::{Body, Failure};
use crate::doc::FeatureId;
use crate::i18n::{tr, Lang};
use crate::implicit::{leaf_key, mesh_within, Expression, LeafSource, Made};
use glam::DVec3;
use kangal_artisan::hash::Fnv;
use kangal_artisan::node::Call;
use kangal_artisan::{Geometry, GeometryData, GeometryKind, Value};
use kangal_implicit::{BrepDistance, BuildError, DistanceLeaf, Graph, NodeId, Tape};
use kangal_mesh::{MeshBody, Quality, Topology};
use std::any::Any;
use std::sync::{Arc, OnceLock};

/// A field on a wire.
#[derive(Debug)]
pub struct FieldShape {
    pub graph: Graph,
    pub root: NodeId,
    /// A box around the inside; none for a field that has no end (a size, an
    /// unbounded lattice).
    pub bounds: Option<(DVec3, DVec3)>,
    /// The bodies behind its leaves, for exact faces of a solid made of it.
    pub sources: Vec<LeafSource>,
    hash: u64,
    /// The coarse mesh shown in the 3D view, made when it is first asked
    /// for.
    shown: OnceLock<Arc<MeshBody>>,
}

/// The cells along the longest side of the coarse mesh.
const SHOWN_CELLS: f64 = 40.0;
/// The most cells the coarse mesh may need.
const SHOWN_MOST: usize = 60_000;

impl FieldShape {
    /// The field `root` of `graph`. The names of its leaves must tell what
    /// they hold apart ([`leaf_name`]): they stand for them in the hash.
    pub fn new(graph: Graph, root: NodeId, sources: Vec<LeafSource>) -> Result<Self, String> {
        let text = graph.to_json(root).ok_or("the field is empty")?;
        let mut h = Fnv::new();
        h.str("field");
        h.str(&text);
        Ok(FieldShape {
            bounds: graph.bounds(root),
            graph,
            root,
            sources,
            hash: h.finish(),
            shown: OnceLock::new(),
        })
    }

    /// A coarse mesh of it, for the 3D view; empty when it has no end.
    fn shown(&self) -> Arc<MeshBody> {
        let made = || {
            let e = self.expression().ok()?;
            let tape = Tape::new(&e.graph, e.root).ok()?;
            let cell = (e.bounds.1 - e.bounds.0).max_element() / SHOWN_CELLS;
            let quality = Quality::Preview;
            let m = mesh_within(&tape, e.bounds, cell, quality, SHOWN_MOST, 4).ok()?;
            Some(Arc::new(m.0.mesh))
        };
        self.shown
            .get_or_init(|| made().unwrap_or_default())
            .clone()
    }

    /// The distance from the surface of a body.
    pub fn of_body(shape: &Shape) -> Result<Self, String> {
        let name = leaf_name("body", shape.content_hash());
        let leaf = BrepDistance::new(name, &shape.solid)
            .map_err(|e| format!("the body gives no distance: {e}"))?;
        let leaf = Arc::new(leaf);
        // Named for the feature when the graph gives its result to the part.
        let faces = (0..shape.solid.faces.len())
            .map(|k| face_name(UNNAMED, 0, k))
            .collect();
        let source = LeafSource {
            leaf: leaf_key(&leaf),
            body: Arc::new(Body::new(shape.solid.clone(), faces)),
        };
        let mut graph = Graph::new();
        let root = graph.leaf(leaf);
        FieldShape::new(graph, root, vec![source])
    }

    /// What a feature of the part made.
    pub fn of_made(made: &Made, feature: FeatureId) -> Result<Self, String> {
        let mut field = FieldShape::new(made.graph.clone(), made.root, made.sources.clone())?;
        // Leaves of features are named by their input's number only: what
        // they hold is told apart by the mesh they gave.
        let mut h = Fnv::new();
        h.u64(field.hash);
        h.u64(feature.0);
        h.u64(mesh_hash(&made.mesh));
        field.hash = h.finish();
        field.bounds = Some(made.bounds);
        Ok(field)
    }

    pub fn into_value(self) -> Value {
        Value::Geometry(Geometry::new(self))
    }

    /// The expression, ready to be meshed; a field without an end is
    /// refused.
    pub(crate) fn expression(&self) -> Result<Expression, String> {
        let bounds = self
            .bounds
            .ok_or("the field has no end: intersect it with a body, or fill a body with it")?;
        Ok(Expression {
            graph: self.graph.clone(),
            root: self.root,
            bounds,
            sources: self.sources.clone(),
            params: Vec::new(),
        })
    }

    /// The result without a mesh, for what only reads the expression.
    pub(crate) fn unmeshed(&self) -> Result<Made, String> {
        let e = self.expression()?;
        Ok(Made {
            graph: e.graph,
            root: e.root,
            bounds: e.bounds,
            mesh: Arc::new(MeshBody::default()),
            topology: Topology::default(),
            cell: 0.0,
            coarse_for: None,
            deviation: 0.0,
            params: e.params,
            warnings: Vec::new(),
            chained: false,
            mesh_only: false,
            sources: e.sources,
            unbound: false,
        })
    }
}

/// The name of a leaf that holds what `hash` stands for.
pub(crate) fn leaf_name(kind: &str, hash: u64) -> String {
    format!("{kind}{hash:016x}")
}

fn size_text(bounds: Option<(DVec3, DVec3)>) -> String {
    match bounds {
        Some((lo, hi)) => {
            let d = hi - lo;
            format!("box {:.3} x {:.3} x {:.3} mm", d.x, d.y, d.z)
        }
        None => "without an end".into(),
    }
}

impl GeometryData for FieldShape {
    fn kind(&self) -> GeometryKind {
        GeometryKind::Field
    }

    fn content_hash(&self) -> u64 {
        self.hash
    }

    fn summary(&self) -> String {
        let steps = self.root.index() + 1;
        format!("field: {steps} steps, {}", size_text(self.bounds))
    }

    fn bounds(&self) -> Option<(DVec3, DVec3)> {
        self.bounds
    }

    fn is_finite(&self) -> bool {
        // The builders refuse numbers that are not finite.
        true
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// A mesh on a wire.
#[derive(Debug)]
pub struct MeshShape {
    pub mesh: Arc<MeshBody>,
    pub topology: Topology,
    hash: u64,
}

fn mesh_hash(mesh: &MeshBody) -> u64 {
    let mut h = Fnv::new();
    h.str("mesh");
    for p in &mesh.positions {
        h.f64(p.x);
        h.f64(p.y);
        h.f64(p.z);
    }
    for t in &mesh.triangles {
        t.iter().for_each(|v| h.u64(u64::from(*v)));
    }
    h.finish()
}

impl MeshShape {
    pub fn new(mesh: Arc<MeshBody>) -> MeshShape {
        MeshShape {
            topology: mesh.topology(),
            hash: mesh_hash(&mesh),
            mesh,
        }
    }

    pub fn into_value(self) -> Value {
        Value::Geometry(Geometry::new(self))
    }

    /// As a result of the part: a mesh and nothing else.
    pub(crate) fn as_made(&self) -> Result<Made, String> {
        let bounds = self.mesh.bounds().ok_or("the mesh is empty")?;
        // A stand-in: what is `mesh_only` is never read as a field.
        let (graph, root) = crate::implicit::stand_in(bounds).ok_or("the mesh is empty")?;
        Ok(Made {
            graph,
            root,
            bounds,
            mesh: self.mesh.clone(),
            topology: self.topology,
            cell: 0.0,
            coarse_for: None,
            deviation: 0.0,
            params: Vec::new(),
            warnings: Vec::new(),
            chained: false,
            mesh_only: true,
            sources: Vec::new(),
            unbound: false,
        })
    }
}

impl GeometryData for MeshShape {
    fn kind(&self) -> GeometryKind {
        GeometryKind::Mesh
    }

    fn content_hash(&self) -> u64 {
        self.hash
    }

    fn summary(&self) -> String {
        let closed = if self.topology.is_watertight() {
            "closed"
        } else {
            "open"
        };
        format!(
            "mesh: {} triangles, {closed}, {}",
            self.mesh.triangles.len(),
            size_text(self.mesh.bounds())
        )
    }

    fn bounds(&self) -> Option<(DVec3, DVec3)> {
        self.mesh.bounds()
    }

    fn is_finite(&self) -> bool {
        self.mesh.positions.iter().all(|p| p.is_finite())
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// At most `most` edges of the triangles of a field or mesh on a wire, for
/// the 3D view: of a large mesh, those of triangles spread over it.
pub fn edges_shown(v: &Value, most: usize) -> Vec<[DVec3; 2]> {
    let Some(g) = v.geometry() else {
        return Vec::new();
    };
    let mesh = match (g.downcast::<FieldShape>(), g.downcast::<MeshShape>()) {
        (Some(f), _) => f.shown(),
        (_, Some(m)) => m.mesh.clone(),
        _ => return Vec::new(),
    };
    let step = (3 * mesh.triangles.len()).div_ceil(most.max(3)).max(1);
    let shown = mesh.triangles.iter().step_by(step);
    shown
        .filter_map(|t| mesh.corners(t))
        .flat_map(|[a, b, c]| [[a, b], [b, c], [c, a]])
        .take(most)
        .collect()
}

pub(crate) fn words(f: &Failure) -> String {
    f.text(Lang::En)
}

pub(crate) fn key_words(key: &'static str) -> String {
    tr(Lang::En, key).to_owned()
}

pub(crate) fn built<T>(r: Result<T, BuildError>) -> Result<T, String> {
    r.map_err(|e| e.to_string())
}

/// A field being put together from the inputs of a block.
#[derive(Default)]
pub(crate) struct Mix {
    pub graph: Graph,
    sources: Vec<LeafSource>,
    /// The hashes of what was taken in: the leaves of two features may bear
    /// one name.
    taken: Vec<u64>,
}

impl Mix {
    /// Takes in the field or body of the value `v`.
    pub fn take(&mut self, v: &Value) -> Result<NodeId, String> {
        let Value::Geometry(g) = v else {
            return Err(format!(
                "a field or a body is needed, not {}",
                v.ty().name()
            ));
        };
        if let Some(f) = g.downcast::<FieldShape>() {
            return self.add(f);
        }
        match g.downcast::<Shape>() {
            Some(s) if s.kind == GeometryKind::Body => self.add(&FieldShape::of_body(s)?),
            _ => Err(format!(
                "a field or a body is needed, not a {}",
                g.kind().name()
            )),
        }
    }

    fn add(&mut self, f: &FieldShape) -> Result<NodeId, String> {
        self.sources.extend(f.sources.iter().cloned());
        self.taken.push(f.hash);
        built(self.graph.import(&f.graph, f.root, &|_| None))
    }

    /// What was taken in so far.
    pub fn hash(&self) -> u64 {
        let mut h = Fnv::new();
        self.taken.iter().for_each(|t| h.u64(*t));
        h.finish()
    }

    /// The field on input `i` of `c`.
    pub fn input(&mut self, c: &Call, i: usize) -> Result<NodeId, String> {
        self.take(c.value(i)?)
    }

    /// The field on the optional input `i`, or the number `or`.
    pub fn sizes(&mut self, c: &Call, i: usize, or: f64) -> Result<NodeId, String> {
        match c.list(i).as_slice() {
            [] => built(self.graph.constant(or)),
            [one] => self.take(one),
            _ => Err(format!("input '{}' takes one field", c.port(i))),
        }
    }

    pub fn leaf(&mut self, leaf: Arc<dyn DistanceLeaf>) -> NodeId {
        self.graph.leaf(leaf)
    }

    /// The field `root` of what was put together.
    pub fn into_field(self, root: NodeId) -> Result<FieldShape, String> {
        let mut field = FieldShape::new(self.graph, root, self.sources)?;
        let mut h = Fnv::new();
        h.u64(field.hash);
        self.taken.iter().for_each(|t| h.u64(*t));
        field.hash = h.finish();
        Ok(field)
    }

    /// Gives `root` as output `o`.
    pub fn give(self, c: &mut Call, o: usize, root: NodeId) -> Result<(), String> {
        let node = |w: &kangal_implicit::Warning| w.node.index() <= root.index();
        for w in self.graph.warnings().iter().filter(|w| node(w)) {
            c.warn(w.message);
        }
        let field = self.into_field(root)?;
        c.set(o, field.into_value());
        Ok(())
    }
}
