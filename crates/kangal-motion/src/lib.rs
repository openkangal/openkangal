// SPDX-License-Identifier: AGPL-3.0-or-later
//! Mechanisms in motion: bodies, rigid or bending a little, held together by joints, moved by
//! drives, weight, springs and contact, and passing it on through teeth,
//! belts and cams.
//!
//! A [`Model`] is a list of bodies with their masses, the joints between
//! them and what acts on them, all told in one position, the one it is drawn
//! in. [`run`] follows it through time:
//!
//! * when the drives decide every motion, the positions, speeds and
//!   accelerations follow from the joints alone, and the forces in the drives
//!   and joints from them (inverse dynamics);
//! * otherwise the free motions are integrated in time.
//!
//! With [`Settings::from_rest`] it first looks for the place where all is in
//! balance, starts there and tells how it swings about it ([`Rest`]).
//!
//! The same equations give the forces either way, so a [`Moment`] holds the
//! same things. [`Outcome::quality`] says how well the energy balances and
//! how far the joints came apart; [`Freedom`] which joints hold the same
//! motion twice, whose forces are then not determined.
//! [`Outcome::loads_on`] gives all that acts on one body at a moment, in
//! balance, for an analysis of its stresses.
//!
//! A body that bends ([`Body::bends`]) carries its joints and loads on
//! bodies that ride on its places ([`Body::riding`]).
//!
//! Any consistent units; with mm, s and t the forces are in N, the moments in
//! N·mm and the energies in mJ. Angles in radians. Design:
//! `docs/design/motion.md`.

mod acceleration;
mod balance;
mod belt;
mod bending;
mod bounce;
mod cam;
mod contact;
mod energy;
mod equation;
mod error;
mod follow;
mod force;
mod freedom;
mod friction;
pub mod hand;
mod integrate;
mod joint;
mod law;
mod lift;
mod linalg;
mod loads;
mod model;
mod moment;
mod outline;
mod peaks;
mod play;
mod project;
mod riding;
mod run;
mod skin;
mod start;
mod state;
mod system;
mod table;
mod teeth;
mod tooth;
mod wear;

pub use balance::{Rest, SmallMotion};
pub use belt::{chain_radius, Belt, BeltNow, BeltWheel, Grip};
pub use bending::{sums, BendNode, Bending, MassPoint, PAIRS};
pub use cam::{Cam, OnCam};
pub use contact::Contact;
pub use energy::Energy;
pub use error::MotionError;
pub use force::{Applied, By, JointSpring, Push, Spring, Stop};
pub use freedom::Freedom;
pub use friction::Friction;
pub use joint::{Along, Coupling, Joint, JointKind};
pub use law::Law;
pub use lift::{cam_shape, lift, CamShape};
pub use loads::{on_body, BodyLoads, OnBody};
pub use model::{Body, Drive, Effort, How, Model, Now, StartAt};
pub use moment::{DriveNow, JointNow, Moment};
pub use outline::{CamOutline, Follower};
pub use play::Play;
pub use run::{run, Outcome, Quality, Settings, Watch};
pub use skin::Skin;
pub use state::{Place, Speed};
pub use table::{beyond, table, Between};
pub use teeth::{Flanks, MeshStiffness, Teeth};
pub use tooth::{ToothPair, ToothedWheel};
pub use wear::{pin_wears, Worn};

#[cfg(test)]
mod tests;
