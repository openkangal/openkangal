// SPDX-License-Identifier: AGPL-3.0-or-later
//! Faces that press on each other and can part, with or without friction.
//!
//! The pressure is a sum of functions of the nodes of one face that are
//! nowhere negative; for each of them the average gap counts. What touches
//! is found in steps (augmented Lagrange with an exact line search), each a
//! linear problem of one structure. Directions and arms are those of the
//! undeformed shape: the faces may slide by a part of an element, no more.
//!
//! * `plan.rs`: the two faces on the meshes, a row per node.
//! * `own.rs`: a body that touches itself, as two faces of it.
//! * `law.rs`: pressure and friction at one node.
//! * `bond.rs`: glue at one node.
//! * `wear.rs`: what is worn off, and a fluid that enters.
//! * `lines.rs`: overlap and sliding of a node as sums over the unknowns.
//! * `bodies.rs`: what the steps ask of the bodies; two ways answer:
//! * `between.rs`: a full matrix between the lines, made by `condensed.rs`,
//!   `ground.rs` and `newton.rs`;
//! * `whole.rs`: all unknowns and sparse matrices, for very many lines;
//!   `touching.rs` adds the nodes that touch.
//! * `condensed.rs`: the bodies as the contacts feel them.
//! * `ground.rs`: what holds a body while its stiffness is reduced.
//! * `newton.rs`: the equations of a step.
//! * `settle.rs`: the steps.
//! * `outcome.rs`: how the joint stands in the end.
//!
//! Design: `docs/design/mesh-connections.md`, "Contact".

mod between;
mod bodies;
mod bond;
mod condensed;
mod ground;
mod law;
mod lines;
mod newton;
mod outcome;
mod own;
mod plan;
mod settle;
mod touching;
mod wear;
mod whole;

pub(crate) use between::Between;
pub(crate) use bodies::{size, Bodies};
pub(crate) use bond::{weakened, Bond};
pub use bond::{Bonding, Glue};
pub(crate) use condensed::{Condensed, Grounds};
pub(crate) use ground::grounds;
pub(crate) use law::{respond, Memory as NodeMemory, Response, Springs};
pub(crate) use lines::{lines, Line, Loosened};
pub(crate) use outcome::{outcome, Outcome};
pub(crate) use own::{plan_own, Own};
pub(crate) use plan::{plan, ContactNode, ContactPlan};
pub(crate) use settle::{Phase, Settler};
pub use wear::{Fluid, Source, Wear};
pub(crate) use whole::Whole;

use super::interface::NodeNormals;
use super::tie::{FaceRef, Follower};
use std::collections::BTreeMap;

/// What the faces do while they touch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ContactLaw {
    /// They slide freely.
    Smooth,
    /// They slide when pushed along harder than this many times the
    /// pressure.
    Friction(f64),
    /// They do not slide.
    Rough,
    /// Glue holds them until it lets go.
    Glued(Glue),
}

/// Where the faces stand before any load.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Start {
    /// They just touch.
    #[default]
    Closed,
    /// This gap everywhere; below zero they press.
    Set(f64),
    /// The gap at each node of the first face to the second one and the
    /// other way round. A node without a value just touches.
    Nodes([BTreeMap<u32, f64>; 2]),
}

/// A joint of two faces that can part.
#[derive(Clone, Debug)]
pub struct Contact {
    pub name: String,
    pub first: FaceRef,
    pub second: FaceRef,
    pub law: ContactLaw,
    pub start: Start,
    pub follower: Follower,
    /// As in [`super::Tie::max_gap`]: how far apart parts of the faces may
    /// be that can come to touch.
    pub max_gap: Option<f64>,
    /// As in [`super::Tie::normals`].
    pub normals: [NodeNormals; 2],
    /// Friction holds no more than this, MPa, however hard they are pressed.
    pub most: Option<f64>,
    /// Parts of the first face can come to touch each other; the second one is
    /// the same. Gaps are those of the places, whatever `start` says.
    pub itself: bool,
    /// They wear where they rub. Only a nonlinear study follows that.
    pub wear: Option<Wear>,
    /// A fluid enters where they are pressed too little. Likewise.
    pub fluid: Option<Fluid>,
}

impl Contact {
    pub fn new(name: impl Into<String>, first: FaceRef, second: FaceRef, law: ContactLaw) -> Self {
        Contact {
            name: name.into(),
            first,
            second,
            law,
            start: Start::default(),
            follower: Follower::default(),
            max_gap: None,
            normals: Default::default(),
            most: None,
            itself: false,
            wear: None,
            fluid: None,
        }
    }

    /// A body that can touch itself anywhere on `face`.
    pub fn itself(name: impl Into<String>, face: FaceRef, law: ContactLaw) -> Self {
        Contact {
            itself: true,
            ..Contact::new(name, face.clone(), face, law)
        }
    }
}

/// How a contact stands under the loads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    /// What touched at the start still does; no friction is overcome.
    Holding,
    /// All that touches slides against friction, or some of it does and
    /// nothing parted.
    Sliding,
    /// Some of it parted, and the rest does not slide as a whole.
    PartlyOpen,
    /// Nothing touches.
    Open,
}

#[cfg(test)]
#[path = "contact_tests.rs"]
mod tests;
#[cfg(test)]
mod timing_tests;
#[cfg(test)]
mod whole_tests;
