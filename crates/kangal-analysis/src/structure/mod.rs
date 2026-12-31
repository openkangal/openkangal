// SPDX-License-Identifier: AGPL-3.0-or-later
//! Several bodies joined to each other, computed together: a static case
//! or the natural frequencies of an assembly
//! (docs/design/analysis-bodies.md).
//!
//! `joint.rs` says how faces of two bodies hold on to each other,
//! `fastener.rs` the same of welds and connectors,
//! `held.rs` what holds them from outside, `masses.rs` what they carry,
//! `floating.rs` what becomes of them when nothing holds them, `edges.rs`
//! loads on edges and corners,
//! `result.rs` what comes out. `check.rs` and `loose.rs` refuse what cannot
//! work, `faces.rs`, `joints.rs` and `loads.rs` turn the rest into a problem
//! of the element layer, `statics.rs` and `modes.rs` solve it and
//! `outcome.rs` says what the joints carry. `linear.rs` serves the studies of
//! a loaded state (`buckling.rs`, `turning.rs`, `wheel.rs`) and the basis of
//! responses by modes (`response.rs`) or by the full equations (`full.rs`), `squeal.rs` says whether
//! friction feeds a motion, `wheel_response/` answers of a wheel to
//! a loaded state (`buckling.rs`, `turning.rs`, `wheel.rs`, `wheel_load.rs`) and the basis of
//! responses by modes (`response.rs`) or by the full equations (`full.rs`), `wheel_response/` answers of a wheel to
//! loads that stand around it; `rotor.rs` makes a rotor of beams
//! (docs/design/loaded-states.md). `errors.rs` says how wrong shapes and states
//! are. `nonlinear/` is the case of plastic
//! metals, large displacements and rubber. Units are those of the crate: mm, N, MPa;
//! densities in kg/m³.

mod buckling;
mod by_place;
mod carried;
mod check;
mod check_fastener;
mod closed;
mod condensed;
pub mod crack;
mod damper;
mod edges;
pub mod errors;
mod faces;
mod fastener;
mod fasteners;
mod fields;
mod filled;
mod floating;
mod followed;
mod full;
mod held;
mod holed;
pub mod impact;
mod joint;
mod joints;
pub(crate) mod leaning;
mod linear;
mod loads;
mod look;
mod loose;
mod masses;
mod modes;
pub mod nonlinear;
mod on_grid;
mod one_body;
mod outcome;
mod pressed;
mod refined;
mod response;
mod result;
mod rotor;
pub mod shaken;
mod spread;
mod squeal;
mod statics;
mod stepped;
mod strained;
mod supported;
mod turning;
mod turns;
pub(crate) mod warmed;
mod wheel;
mod wheel_load;
pub mod wheel_response;

pub use buckling::{compute_buckling_on, BucklingCase, BucklingResult, BucklingShape};
pub use by_place::{
    AlongBar, ByPlace, FaceCoat, MaterialState, PliesOn, StateAt, Warmth, WarmthAt, Within,
};
pub use closed::{ClosedRoom, Filling, Hole, RoomPath, AIR};
pub use condensed::{condense_on, CondensePlan, CondensedPart, KeptPlace, OwnMotion};
pub use damper::{damper_ratios, damper_work, Damper, DamperWork};
pub use edges::EdgeLoad;
pub use fastener::{
    Connector, ConnectorResult, Fastened, GlueResult, Motion, Strut, Weld, WeldPiece, WeldResult,
    WeldShape,
};
pub use filled::{compute_filled_modes_on, Filled, FilledMode, FilledModes};
pub use floating::Floating;
pub use followed::alone;
pub(crate) use followed::{stood, Carried, Stood};
pub use full::{FullCase, FullMotion, FullSwing, FullWay, Stiff};
pub use holed::{Holes, Shares};
pub use joint::{Bolt, FaceJoint, Glue, Joint, JointKind, Spring, StartGap};
pub(crate) use joints::{CARRYING_THREAD, USUAL_BEARING};
pub use kangal_fe::directions::Rod;
pub(crate) use linear::loaded_error;
pub use linear::Shape;
pub use look::{look_at_joints, GapPiece, JointLook, JointStart, StructureLook};
pub use masses::{CarriedMass, MassPlace, Pull};
pub use modes::{compute_loaded_modes_on, compute_structure_modes, compute_structure_modes_on};
pub use on_grid::{
    placed_actions, placed_holds, placed_loads, placed_masses, PlacedAction, PlacedHold,
    PlacedLoad, PlacedMass,
};
pub use pressed::Pressed;
pub use refined::{compute_refined_structure, LoadsOn, RefinedStructure};
pub use response::{modal_basis_on, ModalBasis, Shake};
pub use result::{
    skin_of, BodyRange, JointResult, JointState, Skins, StructureModes, StructureResult,
};
pub use rotor::{rotor_of, BearingPlace, RotorModel, RotorPlan};
pub use spread::{PlaceValue, Spread, Sums, Told};
pub use squeal::{
    compute_squeal_on, AtFriction, PressedState, SquealCase, SquealMotion, SquealResult,
};
pub(crate) use statics::{add_skin, places};
pub use statics::{check_structure, compute_structure, compute_structure_on};
pub(crate) use stepped::stepped;
pub use supported::{holds_along, support_place};
pub use turning::{compute_turning_modes_on, TurningCase, TurningMode, TurningResult};
pub use wheel::{compute_wheel_modes_on, compute_wheel_on, WheelPlan, WheelShape, WheelState};
pub use wheel_load::{
    compute_wheel_buckling_on, compute_wheel_loads_on, SectorAnswer, UnlikeLoads, WheelBuckled,
    WheelBuckles, WheelLoaded,
};

use crate::{compute, Action, AnalysisError, Hold, Material, MeshSpec, Meshed, Narrow, Watch};
use glam::DVec3;
use kangal_geom::brep::{FaceId, Solid};
use std::sync::Arc;

/// Parabolic meshes with up to this many nodes in all are solved by a factor,
/// larger ones by iteration (docs/design/mesh-connections.md, "Large models").
const DIRECT_NODES: usize = 30_000;

/// A body at its place in the assembly.
#[derive(Clone, Debug)]
pub struct Body<'a> {
    /// What it is called in messages.
    pub name: String,
    pub solid: &'a Solid,
    pub material: Material,
    /// Its material where that has directions or follows the temperature of the
    /// place, its warmth included: then no load warms it. `material` is still
    /// about as stiff as it.
    pub by_place: Option<Arc<ByPlace>>,
    /// kg/m³; needed by frequencies and by the loads of the mass.
    pub density: Option<f64>,
    /// 1/K; needed by [`Load::Heat`].
    pub expansion: Option<f64>,
    pub mesh: MeshSpec,
}

/// A face of one of the bodies.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BodyFace {
    /// The number of the body in [`Structure::bodies`].
    pub body: usize,
    pub face: FaceId,
}

/// What holds the structure from outside.
#[derive(Clone, Debug, PartialEq)]
pub struct Restraint {
    pub hold: Hold,
    pub faces: Vec<BodyFace>,
    /// Edges and corners, each with the number of its body.
    pub narrow: Vec<(usize, Narrow)>,
}

/// A load on the structure.
#[derive(Clone, Debug, PartialEq)]
pub enum Load {
    /// An action on faces, which may belong to several bodies. The actions
    /// of the mass and of heat are the variants below.
    Faces {
        action: Action,
        faces: Vec<BodyFace>,
    },
    /// The weight of every body; `pull` in mm/s², the way it falls.
    Gravity { pull: DVec3 },
    /// Everything turns about a line, as in [`Action::Spin`].
    Spin {
        point: DVec3,
        direction: DVec3,
        speed: f64,
        spin_up: f64,
    },
    /// Only these bodies turn about a line, `speed` in rad/s: a rotor in a
    /// housing that stands still.
    Turning {
        bodies: Vec<usize>,
        point: DVec3,
        direction: DVec3,
        speed: f64,
    },
    /// These bodies are `rise` K warmer; none listed: all of them.
    Heat { rise: f64, bodies: Vec<usize> },
    /// The strain each body wants to take because it is warm, at the nodes
    /// of its mesh, as [`crate::heat::warming`] gives it. It needs the mesh
    /// it was made for.
    Warmed { strain: Arc<Vec<Vec<f64>>> },
    /// Forces at many places on the skin of one body, N, as another
    /// computation found them: grains or a liquid on a wall.
    Points {
        body: usize,
        forces: Arc<Vec<PointForce>>,
    },
    /// A pressure that differs from place to place, computed on another
    /// mesh, on every face that lies on its skin.
    Pressed(Arc<Pressed>),
    /// A pressure a formula or a table gives for each place of these faces.
    Spread(Arc<Spread>),
    /// A force and a moment on edges or corners.
    Edges(EdgeLoad),
    /// A pressure on sides of elements that lie on no face of the solid, as
    /// those of a crack: MPa against the solid. It needs the mesh the sides
    /// are of.
    Opened {
        body: usize,
        pressure: f64,
        sides: Arc<Vec<(u32, u8)>>,
    },
    /// How the faces of the restraints [`crate::Hold::Carried`] move: for each
    /// body nodes of its mesh, by rising number, and their displacements, mm
    /// ([`crate::detail::Coarse::moves`]). Only a static study knows them.
    Carried { moves: Arc<Vec<Vec<(u32, DVec3)>>> },
    /// A gas or a liquid closed in by faces. Only a nonlinear case and a blow
    /// know it.
    Room(Arc<ClosedRoom>),
}

/// A force at a place, mm and N.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointForce {
    pub at: DVec3,
    pub force: DVec3,
}

/// Bodies, what joins them and what holds them.
#[derive(Clone, Debug, Default)]
pub struct Structure<'a> {
    pub bodies: Vec<Body<'a>>,
    pub joints: Vec<Joint>,
    pub restraints: Vec<Restraint>,
    /// What the bodies carry without a model of it.
    pub masses: Vec<CarriedMass>,
    /// What becomes of what the restraints leave free, in a static case.
    pub floating: Floating,
}

/// Meshes every body, for several studies on them. [`crate::Stage::Mesh`]
/// comes once for each.
pub fn mesh_structure(
    structure: &Structure,
    watch: &mut Watch,
) -> Result<Vec<Meshed>, AnalysisError> {
    check::check(structure)?;
    let mesh = |b: &Body| compute::mesh(b.solid, &b.mesh, watch);
    let made = structure.bodies.iter().map(mesh);
    made.collect()
}
