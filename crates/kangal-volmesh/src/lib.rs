// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tetrahedral volume meshing of B-rep solids for the simulation layer.
//!
//! The pipeline (docs/design/simulation-core.md, "kangal-volmesh"):
//!
//! 1. **Size field** ([`size`]): a global size, curvature limits (chord sag
//!    and turn angle), and the size controls (faces, edges, vertices, regions
//!    of influence, points, divided edges), graded by a growth rate. The
//!    rules are in docs/design/mesh-sizing.md. On request, elements across
//!    walls and gaps ([`proximity`]).
//! 2. **Edges** are sampled once on their exact curves at the local size,
//!    so the faces on both sides share their boundary points.
//! 3. **Faces** start from the kernel's face triangulation through those
//!    samples, then are made Delaunay by flips and refined by longest-edge
//!    bisection, every new point placed on the exact curve or surface.
//! 4. **Volume**: an incremental Delaunay tetrahedralisation with exact
//!    predicates ([`delaunay`]), made conforming to the surface by splitting
//!    missing boundary edges and triangles on the exact geometry
//!    (a conforming Delaunay boundary recovery), then classified inside and
//!    outside.
//! 5. **Quality**: Delaunay refinement (Shewchuk 1998, "Tetrahedral mesh
//!    generation by Delaunay refinement") inserts circumcentres of tets with a
//!    large radius-edge ratio, too large for the size field, or sliver-flat;
//!    a circumcentre that encroaches on a boundary edge or triangle splits
//!    that instead. Then slivers are removed by vertex smoothing and flips
//!    ([`improve`]).
//! 6. **Output** ([`output`]): Tet4 or Tet10 (mid-side nodes on the exact
//!    curve or surface, checked for positive Jacobians), with node, element
//!    and side sets named after the B-rep faces and edges.
//!
//! Several bodies and the room around them in one mesh: [`space`]. Outlines in
//! a plane: [`flat`].
//!
//! Everything is written from the papers cited in the modules; no code of
//! other meshers is used. Pure Rust, deterministic, no platform code.

mod bends;
mod body_sizes;
pub mod bulge;
mod cavity;
mod controls;
mod crossings;
mod curved;
pub mod delaunay;
mod divisions;
mod edge_points;
mod estimate;
mod failure;
mod feet;
pub mod flat;
mod flips;
mod growth;
mod hash;
mod hold_volume;
mod improve;
mod joined;
mod last;
mod layers;
mod layers_fill;
mod layers_fold;
mod leave_out;
mod led_over;
pub mod mesh_view;
mod mesher;
mod on_surface;
mod output;
pub mod pair;
pub mod predicates;
pub mod proximity;
pub mod quality;
pub mod quality_limits;
mod quality_more;
pub mod quality_report;
mod quality_shapes;
mod recovery;
mod refine;
mod rings;
mod shape;
mod sharp;
pub mod size;
mod sizing;
mod skin;
mod skin_before;
mod smooth;
mod sources;
pub mod space;
mod stop;
mod surface_mesh;
mod sweep;
#[cfg(test)]
mod test_meshes;
pub mod thickness;
mod thickness_report;
mod thickness_walk;
mod tries;
mod turned;
mod untangle;
mod work;

pub use body_sizes::{BodySize, BodySkin};
pub use controls::{Influence, Region, SizePoint};
pub use divisions::{Bias, EdgeDivisions};

pub use estimate::{estimate, estimate_in_detail, face_sizes, Estimate};
pub use failure::{FailedIn, Failure};
pub(crate) use hash::HashMap;

pub use joined::{details, Detail, DetailLength, Details, Gone, Joined};
pub use last::{InAnyCase, NOT_EXACT};
pub use layers::Layers;
pub use proximity::{ProximityReport, Unmet};
pub use rings::Rings;
pub use surface_mesh::{surface_mesh, surface_mesh_of, SurfaceMesh};
pub use sweep::{Method, Sweep, MOST_LAYERS};
pub use thickness::{SharpEdge, Space, Thickness, ThicknessReport};
pub use thickness_report::{smallest_wall, thickness_report};
pub use turned::Turned;
pub use work::{MeshStage, Tell, Told};

use kangal_geom::brep::{EdgeId, FaceId, Solid, VertexId};
use std::fmt;
use work::Work;

/// Element order of the output.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    /// Tet4.
    Linear,
    /// Tet10 with mid-side nodes on the exact geometry.
    Quadratic,
}

/// What to mesh and how fine.
#[derive(Clone, Debug)]
pub struct MeshOptions {
    /// Global target edge length.
    pub size: f64,
    /// Smallest size that curvature may ask for; default `size / 50`. A
    /// control with a smaller size of its own keeps that size.
    pub min_size: Option<f64>,
    /// Largest size. Above `size`, the skin keeps `size` and the elements
    /// grow into the volume up to this; below `size`, it is the global size.
    /// Default: `size`.
    pub max_size: Option<f64>,
    /// Largest chord deviation on curved edges and faces (absolute);
    /// default `size / 20`.
    pub sag: Option<f64>,
    /// Largest turn of the tangent along one element edge, radians.
    pub max_turn: f64,
    /// Elements around a full circle, at least 3; replaces `max_turn`. The
    /// sag may ask for more, the smallest size for fewer.
    pub per_circle: Option<u32>,
    /// Growth rate of sizes away from refined regions (`>= 1`).
    pub growth: f64,
    /// Local sizes on faces: `(face, size)`.
    pub local_sizes: Vec<(FaceId, f64)>,
    /// Local sizes on edges: `(edge, size)`.
    pub edge_sizes: Vec<(EdgeId, f64)>,
    /// Local sizes at vertices, held over the first element.
    pub vertex_sizes: Vec<(VertexId, f64)>,
    /// Edges with a number of divisions (see
    /// [`VolumeMesh::pieces_on_edges`]).
    pub divisions: Vec<EdgeDivisions>,
    /// Spheres, boxes and cylinders with a size inside.
    pub influences: Vec<Influence>,
    /// Other bodies with a size inside.
    pub bodies: Vec<BodySize>,
    /// Sizes at points, as an error estimate gives them.
    pub points: Vec<SizePoint>,
    /// At least this many elements across walls and narrow gaps, as far as
    /// `min_size` lets them ([`proximity`]); `None`: thickness is ignored.
    pub elements_across: Option<u32>,
    /// Edges and faces of the part smaller than this are left out.
    pub leave_out: Option<f64>,
    /// Faces and edges joined for the mesh only.
    pub joined: Joined,
    /// Layers of thin elements along faces. Of a face named twice the
    /// later entry counts.
    pub layers: Vec<Layers>,
    /// Rings of elements round holes.
    pub rings: Vec<Rings>,
    /// Two sides of the part that are to have the same surface mesh.
    pub turned: Option<Turned>,
    /// Tetrahedra, or layers of bricks and wedges.
    pub method: Method,
    /// What to do when the part cannot be meshed as asked for: `None` refuses it.
    pub in_any_case: Option<InAnyCase>,
    /// Largest circumradius over shortest edge of a tet (Delaunay
    /// refinement bound; `2` is guaranteed to terminate, smaller is better
    /// and works in practice).
    pub radius_edge: f64,
    /// Tets with a smaller dihedral angle (degrees) are refined and
    /// improved.
    pub sliver_angle: f64,
    pub order: Order,
    /// Run the sliver removal pass (smoothing and flips).
    pub improve: bool,
    /// Names of the faces for the sets, by face id (missing: `face:<id>`).
    pub face_names: Vec<String>,
    /// Names of the edges for the sets, by edge id (missing: `edge:<id>`).
    pub edge_names: Vec<String>,
    /// Refuse to create more nodes than this.
    pub max_nodes: usize,
    /// Asked between the stages and while refining: `true` ends the meshing
    /// with [`MeshError::Stopped`] (the user pressed Cancel).
    pub stop: Option<fn() -> bool>,
    /// Told at every stage.
    pub tell: Option<Tell>,
    #[doc(hidden)]
    pub work: Work,
}

impl MeshOptions {
    pub fn new(size: f64) -> MeshOptions {
        MeshOptions {
            size,
            min_size: None,
            max_size: None,
            sag: None,
            max_turn: 0.5,
            per_circle: None,
            growth: 1.5,
            local_sizes: Vec::new(),
            edge_sizes: Vec::new(),
            vertex_sizes: Vec::new(),
            divisions: Vec::new(),
            influences: Vec::new(),
            bodies: Vec::new(),
            points: Vec::new(),
            elements_across: None,
            leave_out: None,
            joined: Joined::default(),
            layers: Vec::new(),
            rings: Vec::new(),
            turned: None,
            method: Method::default(),
            in_any_case: None,
            radius_edge: 1.6,
            sliver_angle: 12.0,
            order: Order::Quadratic,
            improve: true,
            face_names: Vec::new(),
            edge_names: Vec::new(),
            max_nodes: 4_000_000,
            stop: None,
            tell: None,
            work: Work::default(),
        }
    }

    /// An error once a stop was asked for, or the tries are at their limit.
    /// Without a stop of its own the work ends with what it is a part of, such
    /// as the preview of a dialog.
    pub(crate) fn check_stop(&self) -> Result<(), MeshError> {
        self.work.count();
        match self.stop {
            Some(stop) if stop() => Err(MeshError::Stopped),
            None if kangal_geom::interrupt::stopped() => Err(MeshError::Stopped),
            _ if self.work.spent() => Err(MeshError::Stopped),
            _ => Ok(()),
        }
    }

    /// The largest turn along one element edge, radians.
    pub(crate) fn turn(&self) -> f64 {
        self.per_circle
            .map_or(self.max_turn, |n| std::f64::consts::TAU / f64::from(n))
    }

    pub(crate) fn face_name(&self, f: usize) -> String {
        self.face_names
            .get(f)
            .cloned()
            .unwrap_or_else(|| format!("face:{f}"))
    }

    pub(crate) fn edge_name(&self, e: usize) -> String {
        self.edge_names
            .get(e)
            .cloned()
            .unwrap_or_else(|| format!("edge:{e}"))
    }
}

/// Where a node lies on the B-rep.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeOn {
    Vertex(VertexId),
    Edge(EdgeId),
    Face(FaceId),
    Interior,
}

/// Quality and size of a mesh.
#[derive(Clone, Debug, Default)]
pub struct MeshStats {
    pub nodes: usize,
    pub tets: usize,
    pub boundary_triangles: usize,
    /// Smallest and largest dihedral angle over all tets (degrees, of the
    /// straight-sided corner tets).
    pub min_dihedral: f64,
    pub max_dihedral: f64,
    /// Largest circumradius over shortest edge.
    pub max_radius_edge: f64,
    /// Number of tets with a dihedral angle below 10 degrees.
    pub below_10_deg: usize,
    /// Smallest Jacobian ratio of the curved Tet10 elements; 1 for
    /// straight elements and for Tet4.
    pub min_jacobian_ratio: f64,
    /// Seconds spent in each stage, in the tries that failed too: surface,
    /// recovery, refinement, improvement, output. Their sum is what the mesh
    /// took.
    pub seconds: [f64; 5],
    /// What the mesher had to do differently from what was asked, in plain
    /// words; empty when all went as asked.
    pub notes: Vec<String>,
}

/// A volume mesh of a solid.
#[derive(Clone, Debug)]
pub struct VolumeMesh {
    /// Tetrahedra, or bricks and wedges, one block of each type, with node sets, element
    /// sets and side sets named after the B-rep faces and edges.
    pub mesh: kangal_field::Mesh,
    /// For each node, where it lies on the B-rep (mid-side nodes included).
    pub node_on: Vec<NodeOn>,
    /// With `MeshOptions::elements_across`: what it did and where it could
    /// not be met.
    pub proximity: Option<ProximityReport>,
    pub stats: MeshStats,
}

/// Why a solid could not be meshed.
#[derive(Clone, Debug, PartialEq)]
pub enum MeshError {
    /// The body is not a solid, or the size is not positive.
    BadInput(String),
    /// A face could not be triangulated, or the surface mesh is not closed.
    Surface(String),
    /// The surface could not be recovered in the tetrahedralisation.
    Recovery(String),
    /// A failure at a place of the part, with the faces and edges there.
    At(Box<Failure>),
    /// The part cannot be swept, and only that was asked for.
    NotSwept(String),
    /// More than `max_nodes` nodes would be needed.
    TooManyNodes(usize),
    /// `MeshOptions::stop` asked for it.
    Stopped,
}

impl MeshError {
    /// The place of the failure, when it has one.
    pub fn failure(&self) -> Option<&Failure> {
        match self {
            MeshError::At(f) => Some(f),
            _ => None,
        }
    }
}

impl fmt::Display for MeshError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MeshError::BadInput(s) => write!(f, "bad input: {s}"),
            MeshError::Surface(s) => write!(f, "surface mesh: {s}"),
            MeshError::Recovery(s) => write!(f, "boundary recovery: {s}"),
            MeshError::At(failure) => write!(f, "{failure}"),
            MeshError::NotSwept(s) => write!(f, "it cannot be swept: {s}"),
            MeshError::TooManyNodes(n) => write!(f, "more than {n} nodes needed"),
            MeshError::Stopped => write!(f, "stopped"),
        }
    }
}

impl std::error::Error for MeshError {}

/// Mesh `solid` as [`MeshOptions::method`] says.
pub fn mesh_solid(solid: &Solid, opts: &MeshOptions) -> Result<VolumeMesh, MeshError> {
    let began = mesher::now();
    let mut mesh = by_method(solid, opts)?;
    // What was tried before the tetrahedra, or a sweep, which has no stages.
    let told: f64 = mesh.stats.seconds.iter().sum();
    mesh.stats.seconds[0] += (mesher::since(began) - told).max(0.0);
    Ok(mesh)
}

fn by_method(solid: &Solid, opts: &MeshOptions) -> Result<VolumeMesh, MeshError> {
    tries::check(solid, opts)?;
    let tetrahedra = || match opts.rings.is_empty() {
        true => tries::run(solid, opts),
        false => tries::run(solid, &rings::as_layers(solid, opts)?),
    };
    let Some(own) = opts.method.sweep() else {
        return tetrahedra();
    };
    match sweep::mesh(solid, opts, own) {
        Ok(mesh) => Ok(mesh),
        Err(sweep::Unswept::Because(why)) if matches!(opts.method, Method::SweptIfPossible(_)) => {
            let mut mesh = tetrahedra()?;
            let note = format!("meshed with tetrahedra, not swept: {why}");
            mesh.stats.notes.insert(0, note);
            Ok(mesh)
        }
        Err(e) => Err(e.into()),
    }
}
