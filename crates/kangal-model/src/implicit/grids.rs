// SPDX-License-Identifier: AGPL-3.0-or-later
//! Voxel grids in implicit bodies (docs/design/voxel-grid.md): the Voxel Grid
//! generator, which samples its input into signed distances at every update,
//! and grids kept in the part itself, which the expression reads as the leaves
//! `grid0`, `grid1`, ...
//!
//! A kept grid is either distances (a body) or a field (sizes a wall or a
//! strut takes, in mm). Where it came from can be kept beside it.

use super::grid_mesh::{MeshInput, Report, HOLES, PIECES};
use super::{raw, Generator, Grade, Grading, ImplicitBody, Input, Param};
use crate::body::{Body, Failure};
use crate::doc::FeatureId;
use crate::surface_texture::{base64_decode, base64_encode};
use glam::DVec3;
use kangal_implicit::{DistanceLeaf, Graph, GridLeaf, NodeId, Tape};
/// The grids themselves, for those who fill or read one.
pub use kangal_voxel as voxel;
use kangal_voxel::{smoothing, Dense, Frame, Smoothness, Sparse, SparseError};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;
use std::sync::{Arc, Mutex};

/// The most bytes of one kept grid.
pub const MAX_BYTES: usize = 48 << 20;
/// The band of a Voxel Grid whose own is 0, in voxels.
pub const USUAL_BAND: f64 = 4.0;

/// How far a Voxel Grid evens its distances out, mm; 0 or absent: not.
pub const SMOOTH: &str = "Smooth";

/// The name of the leaf that reads kept grid `i`.
pub fn grid_leaf_name(i: usize) -> String {
    format!("grid{i}")
}

/// The bytes of a grid: shared by the copies of a feature, base64 in the
/// file.
#[derive(Clone)]
pub struct GridBytes(Arc<Vec<u8>>);

impl GridBytes {
    pub fn new(bytes: Vec<u8>) -> GridBytes {
        GridBytes(Arc::new(bytes))
    }

    pub fn as_slice(&self) -> &[u8] {
        &self.0
    }
}

impl PartialEq for GridBytes {
    fn eq(&self, other: &GridBytes) -> bool {
        Arc::ptr_eq(&self.0, &other.0) || self.0 == other.0
    }
}

impl fmt::Debug for GridBytes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "GridBytes({} bytes)", self.0.len())
    }
}

impl Serialize for GridBytes {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&base64_encode(&self.0))
    }
}

impl<'de> Deserialize<'de> for GridBytes {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<GridBytes, D::Error> {
        let text = String::deserialize(d)?;
        let bytes = base64_decode(&text)
            .ok_or_else(|| serde::de::Error::custom("the stored grid is not base64"))?;
        Ok(GridBytes(Arc::new(bytes)))
    }
}

/// What the numbers of a kept grid are.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum GridKind {
    /// Signed distances from a surface, below zero inside.
    Distance,
    /// Any number at a place, such as a wall thickness in mm.
    Field,
}

/// A voxel grid kept in the part.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StoredGrid {
    pub kind: GridKind,
    pub data: GridBytes,
}

/// The grid is larger than [`MAX_BYTES`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StoreError {
    pub bytes: usize,
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mb = |n: usize| n.div_ceil(1 << 20);
        let (own, most) = (mb(self.bytes), mb(MAX_BYTES));
        write!(f, "{own} MB, at most {most} MB: use a larger voxel")
    }
}

impl std::error::Error for StoreError {}

impl StoredGrid {
    fn new(kind: GridKind, bytes: Vec<u8>) -> Result<StoredGrid, StoreError> {
        if bytes.len() > MAX_BYTES {
            return Err(StoreError { bytes: bytes.len() });
        }
        let data = GridBytes(Arc::new(bytes));
        Ok(StoredGrid { kind, data })
    }

    /// Signed distances, in the coordinates of the part.
    pub fn distance(grid: &Sparse) -> Result<StoredGrid, StoreError> {
        StoredGrid::new(GridKind::Distance, grid.to_bytes())
    }

    /// Numbers at places, in the coordinates of the part.
    pub fn field(grid: &Dense<f32>) -> Result<StoredGrid, StoreError> {
        StoredGrid::new(GridKind::Field, grid.to_bytes())
    }

    /// The leaf `name` that reads it.
    fn leaf(&self, name: String) -> Result<Arc<dyn DistanceLeaf>, Failure> {
        let bytes = self.data.as_slice();
        let damaged = |e: kangal_voxel::StoredError| raw("err_gt_grid", e.to_string());
        Ok(Arc::new(match self.kind {
            GridKind::Distance => {
                GridLeaf::distance(name, Sparse::from_bytes(bytes).map_err(damaged)?)
            }
            GridKind::Field => GridLeaf::field(name, Dense::from_bytes(bytes).map_err(damaged)?),
        }))
    }
}

/// Where the grids of a feature were worked out: shown, and compared by the
/// analysis it names. The part cannot tell by itself whether it is out of
/// date, as the analysis reads the part and not the other way round.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GridOrigin {
    /// The document it came from.
    pub document: String,
    /// The study in it.
    pub study: String,
    /// What the result depended on, as the analysis writes it.
    pub stamp: String,
}

impl ImplicitBody {
    /// `input` sampled into voxels of side `voxel`.
    pub fn voxel_grid(input: Option<FeatureId>, voxel: f64) -> ImplicitBody {
        ImplicitBody::with(
            Generator::VoxelGrid,
            input.into_iter().collect(),
            &[("Voxel", voxel), ("Band", 0.0)],
        )
    }

    /// A body of grids kept in the part: `graph` (`kangal-implicit` JSON) reads
    /// them as `grid0`, `grid1`, ... and features of the part as `in0`, ...;
    /// without a graph the first grid is the body.
    pub fn from_grids(
        graph: Option<String>,
        inputs: Vec<FeatureId>,
        params: Vec<Param>,
        grids: Vec<StoredGrid>,
        origin: Option<GridOrigin>,
    ) -> ImplicitBody {
        let base = match graph {
            Some(graph) => ImplicitBody::graph(graph, inputs, params),
            None => ImplicitBody::voxel_grid(None, 1.0),
        };
        ImplicitBody {
            grids,
            origin,
            ..base
        }
    }

    /// Lets the wall or strut radius of a fill follow the kept field
    /// `sizes` (mm), held between the feature's own value and `most`.
    pub fn size_by_field(&mut self, sizes: StoredGrid, most: f64, origin: Option<GridOrigin>) {
        self.grids = vec![sizes];
        self.origin = origin;
        self.set_grading(Grading {
            thickness: Grade::Stored,
            ..self.grading.clone()
        });
        let name = format!("{}Most", self.first_name());
        self.set_param(&name, most);
    }

    /// Does it hold a field a wall or a strut can follow?
    pub fn has_stored_sizes(&self) -> bool {
        self.grids
            .first()
            .is_some_and(|g| g.kind == GridKind::Field)
    }

    /// Does its expression read a grid sampled at the update?
    pub(super) fn samples(&self) -> bool {
        self.generator == Generator::VoxelGrid && self.grids.is_empty()
    }
}

/// What was sampled: held, so that its address stays its own.
#[derive(Clone)]
enum Source {
    Body(Arc<Body>),
    Made(Arc<super::Made>),
    Mesh(MeshInput),
}

impl Source {
    fn same(&self, other: &Source) -> bool {
        match (self, other) {
            (Source::Body(a), Source::Body(b)) => Arc::ptr_eq(a, b),
            (Source::Made(a), Source::Made(b)) => Arc::ptr_eq(a, b),
            (Source::Mesh(a), Source::Mesh(b)) => a.same(b),
            _ => false,
        }
    }
}

pub(super) fn too_fine(e: SparseError) -> Failure {
    raw("err_gt_grid_fine", e.to_string())
}

/// The distances of `root`, which promises them, in a band.
fn sample_distances(tape: &Tape, frame: Frame, band: f64) -> Result<Sparse, Failure> {
    let stopped = &kangal_kernel::interrupt::stopped;
    Sparse::of(frame, band, |p| tape.eval(p), stopped).map_err(too_fine)
}

/// The distances of a field that promises only its sign: found from where
/// it changes sign, so the grid is a true distance again.
fn sample_field(tape: &Tape, frame: Frame, band: f64) -> Result<Sparse, Failure> {
    let field = Dense::of(frame, |p| tape.eval(p) as f32).map_err(|e| too_fine(e.into()))?;
    let made = kangal_voxel::distance::signed_distance(&field, 0.0, Smoothness::Linear)
        .ok_or_else(|| Failure::from("err_gt_empty"))?;
    Sparse::of_dense(&made, band).map_err(too_fine)
}

/// The band in mm of a grid of `voxel`, which must be a size.
fn band_of(voxel: f64, band: f64) -> Result<f64, Failure> {
    if !(voxel.is_finite() && voxel > 1e-3) {
        return Err("err_gt_voxel".into());
    }
    Ok(if band > 0.0 { band } else { USUAL_BAND * voxel })
}

/// `root` sampled into voxels of side `voxel`, with distances up to `band`
/// from the surface (0: four voxels).
pub(crate) fn sample(
    graph: &Graph,
    root: NodeId,
    bounds: (DVec3, DVec3),
    voxel: f64,
    band: f64,
) -> Result<Sparse, Failure> {
    let band = band_of(voxel, band)?;
    let frame = Frame::around(bounds.0, bounds.1, voxel, 2).map_err(|e| too_fine(e.into()))?;
    let tape = Tape::new(graph, root).map_err(|e| raw("err_gt_graph", e.to_string()))?;
    let distance = graph.kind(root).is_some_and(|k| k.is_distance());
    if distance {
        sample_distances(&tape, frame, band)
    } else {
        sample_field(&tape, frame, band)
    }
}

/// What a grid is worked out from besides its input.
const VALUES: [&str; 5] = ["Voxel", "Band", SMOOTH, HOLES, PIECES];

/// The last grid sampled.
struct Last {
    from: Source,
    values: [Option<f64>; 5],
    leaf: Arc<GridLeaf>,
    /// What was done to a mesh.
    report: Option<Report>,
}

static LAST: Mutex<Option<Last>> = Mutex::new(None);

pub(super) fn forget() {
    super::last::take(&LAST);
}

/// What was done to the mesh `data` samples, once it is sampled.
pub fn mesh_report(data: &ImplicitBody, mesh: &MeshInput) -> Option<Report> {
    let last = LAST.lock().ok()?;
    let own = last.as_ref()?;
    let same = own.from.same(&Source::Mesh(mesh.clone())) && own.values == values(data);
    own.report.filter(|_| same)
}

fn values(data: &ImplicitBody) -> [Option<f64>; 5] {
    VALUES.map(|n| data.param(n))
}

/// The grid of a Voxel Grid's input, as the leaf `grid0`. The last one is
/// remembered: the dialog, its OK and the update ask for the same.
pub(super) fn sampled(
    data: &ImplicitBody,
    input: Option<&Input>,
) -> Result<Arc<GridLeaf>, Failure> {
    let input = input.ok_or_else(|| Failure::from("err_gt_missing"))?;
    let from = match input {
        Input::Leaf(_, body) => Source::Body(body.clone()),
        Input::Field(made) => Source::Made(made.clone()),
        Input::Mesh(mesh) => Source::Mesh(mesh.clone()),
    };
    let values = values(data);
    if let Ok(last) = LAST.lock() {
        if let Some(own) = last.as_ref() {
            if own.from.same(&from) && own.values == values {
                return Ok(own.leaf.clone());
            }
        }
    }
    let [voxel, band, even] = [0, 1, 2].map(|n| values[n].unwrap_or(0.0));
    let mut report = None;
    let mut grid = match input {
        Input::Field(made) => sample(&made.graph, made.root, made.bounds, voxel, band)?,
        Input::Leaf(leaf, _) => {
            let mut graph = Graph::new();
            let root = graph.leaf(leaf.clone());
            let bounds = graph
                .bounds(root)
                .ok_or_else(|| Failure::from("err_gt_unbounded"))?;
            sample(&graph, root, bounds, voxel, band)?
        }
        Input::Mesh(mesh) => {
            let band = band_of(voxel, band)?;
            let (grid, told) = mesh.sample(data, voxel, band)?;
            report = Some(told);
            grid
        }
    };
    if even > 0.0 {
        if even > smoothing::MOST * voxel * (1.0 + 1e-9) {
            return Err("err_gt_smooth".into());
        }
        smoothing::smooth(&mut grid, even, &kangal_kernel::interrupt::stopped);
    }
    if kangal_kernel::interrupt::stopped() {
        return Err("err_gt_grid_fine".into());
    }
    let leaf = Arc::new(GridLeaf::distance(grid_leaf_name(0), grid));
    if let Ok(mut last) = LAST.lock() {
        *last = Some(Last {
            from,
            values,
            leaf: leaf.clone(),
            report,
        });
    }
    Ok(leaf)
}

/// The leaves `grid0`, `grid1`, ... of `data`: those kept in the part, or
/// the one sampled now.
pub(super) fn grid_leaves(
    data: &ImplicitBody,
    input: Option<&Input>,
) -> Result<Vec<Arc<dyn DistanceLeaf>>, Failure> {
    if data.samples() {
        return Ok(vec![sampled(data, input)?]);
    }
    let own = data.grids.iter().enumerate();
    own.map(|(i, g)| g.leaf(grid_leaf_name(i))).collect()
}

/// A wall or an offset may not go past the band of a grid it is made from:
/// there the grid holds no distances any more.
pub(crate) fn check_reach(graph: &Graph, root: NodeId) -> Result<(), Failure> {
    let past = -graph.reach(root);
    if past > 1e-9 {
        let mm = crate::command::number_text(past, 3);
        return Err(raw("err_gt_band", format!("by {mm} mm")));
    }
    Ok(())
}

/// The grid a Voxel Grid samples, ready to be kept in the part.
pub fn kept(
    doc: &crate::doc::Document,
    out: &crate::build::Build,
    data: &ImplicitBody,
    body: &dyn Fn(FeatureId) -> Option<Arc<Body>>,
) -> Result<StoredGrid, Failure> {
    let first = *data.inputs.first().ok_or("err_gt_missing")?;
    let input = super::input(doc, out, body, 0, first, true)?;
    let leaf = sampled(data, Some(&input))?;
    let grid = leaf.sparse().ok_or("err_gt_grid")?;
    StoredGrid::distance(grid).map_err(|e| raw("err_gt_grid_fine", e.to_string()))
}
