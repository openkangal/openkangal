// SPDX-License-Identifier: AGPL-3.0-or-later
//! Structural analysis of a B-rep solid: the crate that joins the geometry
//! (`kangal-kernel`), the volume mesher (`kangal-volmesh`) and the finite
//! element solver (`kangal-fe`). A [`StaticCase`] says what is computed in
//! terms of the solid's faces; [`compute`] meshes, solves and recovers the
//! stresses. It knows nothing of documents, names or user interfaces: the
//! analysis document of `kangal-core` maps its features to a case
//! (docs/design/analysis-document.md).
//!
//! Units: mm, N and MPa (N/mm²), so energy is in N·mm (1000 to the joule).

pub mod adjoint;
mod compute;
mod copies;
pub mod coupled;
pub mod course;
mod cut_forces;
mod cut_nodes;
pub mod detail;
pub mod electro;
pub mod false_peaks;
pub mod fastening;
pub mod fatigue;
mod field_finer;
pub mod finer;
pub mod flow;
pub mod flow_structure;
mod followed;
mod frequency;
pub mod gap;
pub mod heat;
mod hole;
mod joined;
mod judge;
pub mod laid;
pub mod laminate;
mod loads;
pub mod machine;
mod material_axes;
mod meshed;
mod meshed_bytes;
mod motion;
mod narrow;
mod off_face;
mod own_stress;
mod paired;
mod parted;
mod plan;
mod principal;
mod reactions;
mod read;
mod refine;
mod residual;
mod rounding;
mod same_shape;
mod section;
#[cfg(test)]
mod shapes_tests;
mod skin;
mod skin_faces;
pub mod slice;
pub mod solved;
pub mod sound;
pub mod structure;
mod sums;
mod supports;
mod symmetric;
pub mod thin;
pub mod told_stages;
pub mod waves;

pub use compute::{compute, compute_on, mesh};
pub use copies::rigid_copy;
pub use cut_forces::{CutPiece, CutStress};
pub use cut_nodes::VolumePull;
pub use field_finer::FieldRounds;
pub use followed::Followed;
pub use frequency::{
    compute_frequency, FrequencyCase, FrequencyResult, Mode, MAX_MODES, TONNE_PER_MM3,
};
pub use hole::Opening;
pub use judge::{mode_remainder, Cause, Judged};
pub use kangal_fe::error::{
    behaviour, extrapolate, judge_peak, Behaviour, Extrapolation, Peak, Watched,
};
pub use kangal_post::PostError;
pub use kangal_volmesh::quality::QualityError;
pub use kangal_volmesh::quality_limits::{BadSide, Measure, QualityLimits};
pub use kangal_volmesh::quality_report::{
    Histogram, MeasureReport, QualityReport, Rating, WorstElement,
};
pub use kangal_volmesh::{
    Bias, BodySize, BodySkin, Detail, DetailLength, Details, EdgeDivisions, Estimate, FailedIn,
    Failure, Gone, InAnyCase, Influence, Joined, Layers, MeshError, MeshStats, Method, Region,
    Rings, Space, Sweep, Turned, Unmet,
};
pub use material_axes::MaterialAxes;
pub use meshed::{Meshed, Outside, Paint, Shown};
pub use motion::{free_motions, free_ways};
pub use narrow::Narrow;
pub use own_stress::FreeStrain;
pub use paired::{mesh_pair, same_faces};
pub use parted::Part;
pub use plan::{
    details, estimate, estimate_in_detail, is_too_many, match_sizes, propose, smallest_wall,
    Meeting, Proposal,
};
pub use principal::principal_stresses;
pub use read::{Mix, Reader};
pub use refine::{compute_refined, stages as refine_stages, Pass, Refine, Refined};
pub use residual::residual_on;
pub use same_shape::SameShape;
pub use section::{cut, level_surface, Between, Cut};
pub use skin_faces::{turning_shares, CornerStress};
pub use sums::{over_body, over_section, Summed};

/// Said when factors of buckling are asked for under loads that strain nothing.
pub(crate) const NO_STRAIN: &str =
    "nothing presses the part: its loads strain it nowhere, so there is no factor. Give it a load";

use glam::DVec3;
use kangal_geom::brep::{EdgeId, FaceId, Solid};
use std::fmt;

const WASM: bool = cfg!(target_arch = "wasm32");

/// The largest number of corner nodes a mesh may have (a parabolic mesh has
/// about eight times as many nodes in all). Beyond it the equations and the
/// coarse factor of their iterative solution need more memory than a usual
/// computer has; a wasm program can have less still. Estimates:
/// docs/design/simulation-core.md, "Iterative solution".
pub const MAX_CORNER_NODES: usize = if WASM { 20_000 } else { 100_000 };

/// Parabolic meshes up to this many corner nodes are solved by
/// factorisation, larger ones by iteration; so are those whose factor would
/// take more than `kangal_limits::memory`.
pub const DIRECT_CORNER_NODES: usize = if WASM { 6_000 } else { 20_000 };

/// An isotropic linear elastic material.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Material {
    /// Young's modulus, MPa.
    pub young: f64,
    /// Poisson's ratio, below 0.5.
    pub poisson: f64,
}

/// How the solid is meshed.
#[derive(Clone, Debug, PartialEq)]
pub struct MeshSpec {
    /// The element edge length, mm.
    pub size: f64,
    /// The largest distance between an element edge and the curve it
    /// stands for, mm.
    pub sag: f64,
    /// Parabolic (ten-node) elements; linear ones are far too stiff in
    /// bending and serve quick looks only.
    pub parabolic: bool,
    /// Smaller sizes on faces.
    pub local_sizes: Vec<(FaceId, f64)>,
    pub detail: MeshDetail,
}

/// What the mesher is told besides the sizes; `None` leaves it to the usual
/// value (docs/design/analysis-options.md, "Mesh").
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MeshDetail {
    /// The smallest size curvature and thin walls may ask for, mm; usually
    /// an eighth of the size.
    pub min_size: Option<f64>,
    /// Elements around a full circle; usually eight.
    pub per_circle: Option<u32>,
    /// How much larger the next element may be; usually 1.5.
    pub growth: Option<f64>,
    /// Elements across walls and narrow gaps; usually not looked at.
    pub across: Option<u32>,
    /// Edges and faces smaller than this are left out, mm; usually none.
    pub leave_out: Option<f64>,
    /// Faces and edges joined for the mesh only.
    pub joined: Joined,
    /// Smaller sizes on edges.
    pub edge_sizes: Vec<(EdgeId, f64)>,
    /// Edges with a number of elements.
    pub divisions: Vec<EdgeDivisions>,
    /// Sizes inside regions of space.
    pub influences: Vec<Influence>,
    /// Sizes inside other bodies.
    pub bodies: Vec<BodySize>,
    /// Thin layers along faces.
    pub layers: Vec<Layers>,
    /// Rings of elements round holes.
    pub rings: Vec<Rings>,
    /// Two sides, turned copies of each other, that get the same surface mesh.
    pub turned: Option<Turned>,
    /// Tetrahedra, or layers of bricks and wedges.
    pub method: Method,
    /// What to do when the part cannot be meshed so; `None`: say it.
    pub in_any_case: Option<InAnyCase>,
}

impl MeshSpec {
    /// The size and sag proposed for a solid
    /// (docs/design/analysis-behaviour.md, section 9): a sixteenth of its
    /// longest side, and a sag of 0.16 of the size.
    pub fn of(solid: &Solid) -> MeshSpec {
        Self::of_size(default_size(&bounds(solid)))
    }

    /// Parabolic elements of `size` with the usual sag.
    pub fn of_size(size: f64) -> MeshSpec {
        MeshSpec {
            size,
            sag: SAG_OF_SIZE * size,
            parabolic: true,
            local_sizes: Vec::new(),
            detail: MeshDetail::default(),
        }
    }
}

/// The sag proposed with an element size, as a part of it.
pub const SAG_OF_SIZE: f64 = 0.16;

/// The element size proposed for a box of these corners: a sixteenth of
/// its longest side, rounded to two digits.
pub fn default_size(corners: &[DVec3; 2]) -> f64 {
    let raw = (corners[1] - corners[0]).max_element() / 16.0;
    if !(raw > 0.0 && raw.is_finite()) {
        return 1.0;
    }
    plan::two_digits(raw)
}

/// The corners of the box around a solid's display triangles.
fn bounds(solid: &Solid) -> [DVec3; 2] {
    let tess = kangal_geom::tess::tessellate(solid);
    let (lo, hi) = tess.bounds().unwrap_or((DVec3::ZERO, DVec3::ZERO));
    [lo, hi]
}

/// Three directions at each point of the part.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Axes {
    /// The axes of the part.
    Part,
    /// Three unit vectors square to each other, right-handed.
    Turned([DVec3; 3]),
    /// Radial, tangential and axial about a line.
    Around { point: DVec3, direction: DVec3 },
}

/// What holds the part.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hold {
    /// Nothing moves.
    Clamp,
    /// The points stay on the face but slide along it.
    Slide,
    /// Along each direction the displacement of every point, mm: 0 holds
    /// it, `None` leaves it free.
    Directions {
        axes: Axes,
        values: [Option<f64>; 3],
    },
    /// A bed of springs, N/mm³: the pressure that moves the face by 1 mm,
    /// square to it and along it. It also pulls.
    Elastic { across: f64, along: f64 },
    /// A bed that presses but does not pull; without `across` it does not
    /// give way. `along` counts where the face is pressed.
    Resting { across: Option<f64>, along: f64 },
    /// Each point moves as another study says, which looks at the detail only
    /// roughly: [`structure::Load::Carried`] has the displacements.
    Carried,
}

/// A restraint on faces, edges and corners. The last two only clamp or hold
/// directions.
#[derive(Clone, Debug, PartialEq)]
pub struct Restraint {
    pub hold: Hold,
    pub faces: Vec<FaceId>,
    pub narrow: Vec<Narrow>,
}

/// A load on faces.
#[derive(Clone, Debug, PartialEq)]
pub struct Load {
    pub action: Action,
    pub faces: Vec<FaceId>,
}

/// What a load does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    /// MPa on every face; positive pushes into the part.
    Pressure(f64),
    /// The total force over all the faces together, N, global axes.
    Force(DVec3),
    /// The total force square to the faces, N, even over them; positive
    /// pushes into the part.
    NormalForce(f64),
    /// A force per area, MPa, that goes `along` a direction (any length)
    /// whatever way the faces look. `projected`: per area as seen along the
    /// direction, and only on what looks against it, like a wind or snow.
    Along {
        pressure: f64,
        along: DVec3,
        projected: bool,
    },
    /// A force (N) and a moment (N·mm) that act at a point, on the faces or
    /// away from them; `None`: at the middle of the faces. The faces stay
    /// free to deform.
    Remote {
        force: DVec3,
        moment: DVec3,
        at: Option<DVec3>,
        /// With large displacements both turn along with the faces.
        follows: bool,
    },
    /// A pin or a shaft that presses on one side of a cylinder with this
    /// axis with the total `force`, N, square to the axis.
    Bearing {
        force: DVec3,
        point: DVec3,
        direction: DVec3,
    },
    /// A liquid at rest up to the surface through a point, `density` kg/m³,
    /// pulled `down` with `pull` mm/s².
    Liquid {
        surface: DVec3,
        down: DVec3,
        density: f64,
        pull: f64,
    },
    /// The weight of the body, `pull` in mm/s² the way it falls, `density`
    /// in kg/m³. No faces.
    Gravity { pull: DVec3, density: f64 },
    /// The body turns about a line with `speed` rad/s and gains `spin_up`
    /// rad/s²; `density` in kg/m³. No faces.
    Spin {
        point: DVec3,
        direction: DVec3,
        speed: f64,
        spin_up: f64,
        density: f64,
    },
    /// The whole body is `rise` K warmer than when it was free of stress;
    /// `expansion` in 1/K. No faces.
    Heat { rise: f64, expansion: f64 },
}

/// A linear static case.
#[derive(Clone, Debug)]
pub struct StaticCase<'a> {
    pub solid: &'a Solid,
    pub material: Material,
    pub mesh: MeshSpec,
    pub restraints: Vec<Restraint>,
    pub loads: Vec<Load>,
}

/// The stages of a computation, for the progress shown to the user.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Mesh,
    Solve,
    Stress,
}

impl Stage {
    pub const ALL: [Stage; 3] = [Stage::Mesh, Stage::Solve, Stage::Stress];
}

/// How a computation tells where it stands and asks whether to go on.
pub struct Watch<'a> {
    /// A stage starts; `false` ends the computation.
    pub stage: &'a mut dyn FnMut(Stage) -> bool,
    /// Asked often while meshing and solving; `true` ends the computation.
    /// (A plain function: the mesher keeps it in its options.)
    pub stopped: fn() -> bool,
}

/// The largest value of a field and where it is (on the part as designed).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Extreme {
    pub value: f64,
    pub at: DVec3,
}

/// What a restraint carries: a force (N) and a moment (N·mm) on the part
/// about `at`, the middle of its faces.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reaction {
    pub at: DVec3,
    pub force: DVec3,
    pub moment: DVec3,
}

/// What a static case gives.
#[derive(Clone, Debug)]
pub struct StaticResult {
    /// The nodes of the mesh, on the part as designed.
    pub nodes: Vec<DVec3>,
    /// The displacement of each node, mm.
    pub displacement: Vec<DVec3>,
    /// The von Mises stress at each node, averaged over its elements, MPa.
    pub von_mises: Vec<f64>,
    /// The stress tensor at each node, averaged over its elements, MPa:
    /// xx, yy, zz, yz, xz, xy (the order of kangal-fe).
    pub stress: Vec<[f64; 6]>,
    /// The skin of the mesh: triangles of node indices, outwards. A
    /// parabolic element face makes four.
    pub skin: Vec<[u32; 3]>,
    /// The number of elements.
    pub elements: usize,
    pub max_displacement: Extreme,
    pub max_von_mises: Extreme,
    /// The strain energy, N·mm.
    pub energy: f64,
    /// The resultant of the loads and that of the restraints, N: they
    /// cancel when the solution is in balance.
    pub applied: DVec3,
    pub reaction: DVec3,
    /// What each restraint carries, in their order.
    pub reactions: Vec<Reaction>,
    /// The estimated error, percent of the energy norm; `None` when it
    /// could not be estimated.
    pub error: Option<f64>,
}

/// Why a case gave no result.
#[derive(Clone, Debug, PartialEq)]
pub enum AnalysisError {
    /// A size, a material value or a load is not a usable number, or a
    /// restraint or load has no face of the solid.
    BadInput(&'static str),
    /// The restraints leave the part free to move in this many independent
    /// ways (of six).
    FreeToMove(usize),
    /// The mesher failed.
    Mesh(MeshError),
    /// A restraint or load that cannot act on its faces, in words.
    Condition(String),
    /// The equations could not be solved.
    Solve(String),
    /// The equations need more memory than they may have, and what helps.
    TooLarge(String),
    /// The user stopped it.
    Stopped,
}

impl fmt::Display for AnalysisError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AnalysisError::BadInput(what) => write!(f, "bad input: {what}"),
            AnalysisError::FreeToMove(n) => {
                write!(f, "the restraints leave {n} rigid motions free")
            }
            AnalysisError::Mesh(e) => write!(f, "{e}"),
            AnalysisError::Condition(e) => write!(f, "{e}"),
            AnalysisError::Solve(e) | AnalysisError::TooLarge(e) => write!(f, "solution: {e}"),
            AnalysisError::Stopped => write!(f, "stopped"),
        }
    }
}

impl AnalysisError {
    /// Did only a limit of the program or the computer, or the user, end it?
    /// That says nothing about the design.
    pub fn is_limit(&self) -> bool {
        matches!(
            self,
            AnalysisError::Stopped
                | AnalysisError::TooLarge(_)
                | AnalysisError::Mesh(MeshError::TooManyNodes(_))
        )
    }
}

impl std::error::Error for AnalysisError {}
