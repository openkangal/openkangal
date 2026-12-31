// SPDX-License-Identifier: AGPL-3.0-or-later
//! Statics that depends on how the load got there: plastic metals, large
//! displacements, rubber. Loads act in steps; each step is brought into
//! balance by Newton's method.
//!
//! * `study.rs`, `law.rs`: what is computed, on the bodies and ties of a
//!   [`crate::coupling::Model`]. `result.rs`, `error.rs`: what comes out.
//! * `quality.rs`: how far a step can be trusted. `hand.rs`: simple formulas
//!   to compare with.
//! * `setup.rs`, `steps.rs`, `newton.rs`: the study made ready, the way through
//!   its stages, one step. `forces.rs`, `matrix.rs`, `parallel.rs`: forces and
//!   stiffness of the model. `record.rs`, `support.rs`, `recover.rs`: what is written
//!   down.
//! * `calming.rs`: weak damping, which leads over a jump. `going_on.rs`: the
//!   whole state kept, to go on from another time. `standing.rs`, `changing.rs`:
//!   bodies, holds and joints that come and go.
//! * `motion/`, `inertia.rs`: motion over time, from a loaded state on.
//! * `warming.rs`: the strain warm bodies want to take.
//! * `particles.rs`: the same elements for engines that step through time.
//! * `kind.rs`, `solid.rs`, `swelling.rs`, `apart.rs`, `element.rs`, `follower.rs`: a body in
//!   elements. `plastic.rs`, `renewed.rs`, `creep.rs`, `rubber.rs`, `logstrain.rs`,
//!   `tensor.rs`: a point.
//! * `point/`: a law that comes from elsewhere, and what any law must do.
//! * `joints.rs`, `touch.rs`, `meeting.rs`, `bolts.rs`: faces that can part,
//!   bolts, springs. `point_joints.rs`: welds, connectors, struts.
//!   `turning/`: these with large displacements.
//! * `rooms.rs`: rooms that faces close, full of a gas or a liquid
//!   ([`crate::rooms`]).
//! * `reuse.rs`: corrections without a new factor. `unchanging.rs`: the
//!   stiffness that stays. `path.rs`: the way beyond the largest load.
//!
//! Units: mm, N and MPa, or any that go together. Stress and strain in the
//! order `xx yy zz yz xz xy`, with engineering shear strain.
//! Design: `docs/design/nonlinear.md`.

mod anew;
mod apart;
mod balance;
mod bolts;
mod calming;
mod changing;
mod cords;
mod creep;
mod element;
mod error;
mod faster;
mod follower;
mod forces;
mod going_on;
pub mod hand;
mod inertia;
mod joints;
mod kind;
mod law;
mod logstrain;
mod matrix;
mod meeting;
pub mod motion;
mod newton;
mod parallel;
mod particles;
mod path;
mod plastic;
pub mod point;
mod point_joints;
mod quality;
mod record;
mod recover;
mod relaxing;
mod renewed;
mod result;
mod reuse;
mod rooms;
mod rubber;
mod setup;
mod softening;
mod solid;
mod standing;
mod steps;
mod stiff;
mod study;
mod support;
mod swelling;
mod tensor;
mod touch;
mod turning;
mod unchanging;
mod uneven;
mod warming;

#[cfg(test)]
mod course_tests;
#[cfg(test)]
mod creep_tests;
#[cfg(test)]
mod glue_tests;
#[cfg(test)]
mod joint_tests;
#[cfg(test)]
mod large_tests;
#[cfg(test)]
mod law_tests;
#[cfg(test)]
mod measurements;
#[cfg(test)]
mod own_tests;
#[cfg(test)]
mod path_tests;
#[cfg(test)]
mod plastic_tests;
#[cfg(test)]
mod pressed_tests;
#[cfg(test)]
mod relaxing_tests;
#[cfg(test)]
mod renewed_start_tests;
#[cfg(test)]
mod renewed_tests;
#[cfg(test)]
mod shape_tests;
#[cfg(test)]
mod sliding_tests;
#[cfg(test)]
mod standing_tests;
#[cfg(test)]
mod test_parts;
#[cfg(test)]
mod turning_load_tests;
#[cfg(test)]
mod wear_tests;

pub use anew::{PutRight, Righted, Why};
pub use apart::Apart;
pub use balance::Balance;
pub use cords::Cords;
pub use creep::Creep;
pub use error::NonlinearError;
pub use faster::Faster;
pub use going_on::Paused;
pub use law::{Beyond, Hardening, Law};
pub use particles::{Answered, Particles, MOST_NODES, MOST_POINTS};
pub use path::Follow;
pub use plastic::Memory as PointMemory;
pub use quality::{sheared, Doubt, Quality, Trust, Verdict, SHEARED};
pub use relaxing::{Relaxation, MOST_BRANCHES};
pub use result::{
    BodyState, Cause, ContactState, Ending, Entered, HistoryPoint, KeptStep, Limit, Outcome, Peak,
    Reached, Spread, Worn,
};
pub use rooms::{Room, RoomState};
pub use rubber::Rubber;
pub use softening::Softening;
pub use solid::Sharing;
pub use standing::{Holds, There};
pub use steps::{run, run_on};
pub use stiff::{is_too_stiff, times_in_bending, too_stiff, TooStiff};
pub use study::{Control, Keep, LoadSet, NodeRef, Progress, Stage, Study, Watch, PART_OF_DRAG};
pub(crate) use tensor::{det, inverse};
pub use turning::TurningForce;
pub use uneven::Uneven;
