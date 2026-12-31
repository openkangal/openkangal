// SPDX-License-Identifier: AGPL-3.0-or-later
//! Several meshes and materials in one problem, joined by linear
//! equations between their freedoms: bonded and sliding faces whose
//! meshes do not match, rigid and spreading links to a point, bolts with
//! preload.
//!
//! * `equations.rs`, `transform.rs`: any set of equations resolved into
//!   `u = T q + g` and applied to assembled matrices. No physics.
//! * `surface.rs`, `weights.rs`, `tie.rs`: faces tied to faces.
//! * `turned.rs`: the directions of a sliding tie on a round face.
//! * `links.rs`, `beam.rs`: a point tied to a face, the shank of a bolt.
//! * `point_joint.rs`: points joined in directions of their own: bushings,
//!   springs, hinges and sliders.
//! * `seam.rs`: welds as joints along a line; `seam_average.rs`: their bending
//!   averaged over the elements beside them.
//! * `interface.rs`: where two joined faces meet, and the pressure there.
//! * `contact/`: faces that can part, with or without friction.
//! * `model.rs`, `assemble.rs`, `stiffness.rs`, `solve.rs`, `results.rs`: the
//!   problem, its matrices, the solution and what each connection carries.
//! * `cut.rs`: the cut faces of a sector of a wheel, tied to each other.
//! * `zone.rs`: the part of a face that a bolt presses on.
//! * `reduced.rs`: how the equations without the dependent freedoms are
//!   solved: a factor, or conjugate gradients when there are many.
//! * `modal.rs`: its free vibration; `masses.rs`: what points and nodes weigh
//!   beside the elements.
//! * `condensed.rs`: its matrices, for parts brought down to their points.
//!
//! Design: `docs/design/mesh-connections.md`.

mod assemble;
pub(crate) mod beam;
mod condensed;
pub(crate) mod contact;
mod cut;
mod dense;
mod equations;
mod error;
mod interface;
mod links;
mod look;
pub(crate) mod masses;
mod modal;
mod model;
mod point_joint;
mod reduced;
mod results;
mod seam;
mod seam_average;
mod softened;
mod solve;
mod stiffness;
mod surface;
mod tie;
mod transform;
mod turned;
pub(crate) mod vec3;
mod weights;
mod zone;

#[cfg(test)]
mod bolt_tests;
#[cfg(test)]
mod condensed_tests;
#[cfg(test)]
mod equations_tests;
#[cfg(test)]
mod link_tests;
#[cfg(test)]
mod point_joint_tests;
#[cfg(test)]
mod round_tests;
#[cfg(test)]
mod seam_tests;
#[cfg(test)]
mod test_parts;
#[cfg(test)]
mod tie_tests;

pub use assemble::{Layout, System};
pub use beam::Section;
pub use condensed::Matrices;
pub use contact::{
    Bonding, Contact, ContactLaw, Fluid, Glue, Source as FluidSource, Standing, Start, Wear,
};
pub(crate) use cut::cut_equations;
pub use equations::{ConstraintSet, Equation, Note, NoteKind};
pub use error::CouplingError;
pub use interface::NodeNormals;
pub(crate) use links::Linked;
pub use links::{Link, LinkKind};
pub use look::{ModelLook, NodeLook, PairLook};
pub use modal::{ModeRequest, RigidMotion};
pub use model::{Body, Bolt, Model, Point, PointSpring};
pub(crate) use point_joint::PointBlock;
pub use point_joint::{PointJoint, PointJointForces, Six};
pub use results::{BodySolution, BoltForces, Carried, ContactResult, ModelSolution};
pub use seam::{piece_forces, seam_pieces, Seam, SeamPiece, SpotWeld, WeldParts};
pub use seam_average::averaged_bending;
pub use solve::ModelOptions;
pub(crate) use stiffness::weak_spring;
pub(crate) use tie::Held;
pub use tie::{FaceRef, Follower, Tie, TieKind, TieReport};
pub use transform::{Multipliers, Transform};
pub use weights::TieMethod;
pub use zone::Zone;
