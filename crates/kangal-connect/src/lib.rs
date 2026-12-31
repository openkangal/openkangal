// SPDX-License-Identifier: AGPL-3.0-or-later
//! Finds the faces of an assembly that touch and proposes connections
//! (docs/design/connections.md).
//!
//! [`find`] takes the placed solids of an assembly and a tolerance and gives
//! [`Findings`]: the pairs of faces that touch or nearly touch
//! ([`Contact`]), the bolts among them ([`Bolt`]), what to connect and why
//! ([`Proposal`]), which proposals are alike ([`AlikeGroup`]), and what
//! looks wrong ([`Warning`]). Nothing here depends on the kind of study.
//!
//! [`ConnectionSet`] is the stored model: the connections of an analysis
//! with permanent ids, which proposals are merged into.
//!
//! Units: mm and N; areas in mm², volumes in mm³.

mod alike;
mod bearing;
mod body;
mod bolt;
mod contact;
mod model;
mod overlap;
mod propose;
mod region;
mod round;
mod sampled;
mod skin;
mod thread;
mod through;
mod warn;

pub use alike::{AlikeGroup, Layout};
pub use bolt::{Bearing, Bolt, BoltEnd};
pub use contact::{Contact, ContactKind, Gap};
pub use model::{
    BodyFaces, BoltData, Connection, ConnectionError, ConnectionId, ConnectionKind, ConnectionSet,
    Measured, Merged, Origin, Settings, Side, Stiffness,
};
pub use propose::{Faces, Proposal, ProposalKind};
pub use warn::{Warning, WarningKind};

use body::Body;
use kangal_geom::brep::Solid;
use kangal_geom::transform::Transform;
use kangal_geom::{interrupt, parallel};
use serde::Serialize;
use std::fmt;

/// A solid of the assembly at its place.
#[derive(Clone, Debug)]
pub struct Placed<'a> {
    /// The permanent number of the body in its document; it is what the
    /// stored connections refer to.
    pub id: u64,
    pub name: String,
    /// In its own coordinates. Instances of one part should share the same
    /// reference: it is then prepared once.
    pub solid: &'a Solid,
    pub transform: Transform,
    /// Whether it is a bolt, where that is known (a part of the standard
    /// library); `None`: its shape tells.
    pub is_bolt: Option<bool>,
}

/// What counts as touching.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Options {
    /// Faces no farther apart, or no deeper in each other, than this are a
    /// contact, mm.
    pub tolerance: f64,
    /// A connection covering less than this part of the smaller face is
    /// reported as very small.
    pub small_share: f64,
}

impl Default for Options {
    fn default() -> Options {
        Options {
            tolerance: 0.1,
            small_share: 0.01,
        }
    }
}

/// Why nothing was found out.
#[derive(Clone, Debug, PartialEq)]
pub enum FindError {
    /// The tolerance is not a positive number, or the small share is not
    /// between 0 and 1.
    BadOptions(&'static str),
    /// Two bodies have the same permanent number.
    SameId(u64),
    /// Cancelled ([`kangal_geom::interrupt`]).
    Stopped,
}

impl fmt::Display for FindError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FindError::BadOptions(what) => write!(f, "bad value: {what}"),
            FindError::SameId(id) => write!(f, "two bodies have the number {id}"),
            FindError::Stopped => write!(f, "stopped"),
        }
    }
}

impl std::error::Error for FindError {}

/// What was found. Bodies are numbered as in the input, faces as in their
/// solids.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Findings {
    pub contacts: Vec<Contact>,
    pub bolts: Vec<Bolt>,
    pub proposals: Vec<Proposal>,
    pub groups: Vec<AlikeGroup>,
    pub warnings: Vec<Warning>,
}

/// The contacts, bolts, proposals and warnings of an assembly. Can be
/// stopped through [`kangal_geom::interrupt`]. The result does not depend on
/// the number of threads.
pub fn find(parts: &[Placed], options: &Options) -> Result<Findings, FindError> {
    if !(options.tolerance.is_finite() && options.tolerance > 0.0) {
        return Err(FindError::BadOptions("the tolerance must be above zero"));
    }
    if !(0.0..=1.0).contains(&options.small_share) {
        return Err(FindError::BadOptions("the small share must be in 0 to 1"));
    }
    let mut ids: Vec<u64> = parts.iter().map(|p| p.id).collect();
    ids.sort_unstable();
    if let Some(w) = ids.windows(2).find(|w| w[0] == w[1]) {
        return Err(FindError::SameId(w[0]));
    }
    let tol = options.tolerance;
    let bodies = Body::prepare(parts);
    let near = body::near_pairs(&bodies, tol);
    let stop = || interrupt::stopped().then_some(FindError::Stopped);
    if let Some(e) = stop() {
        return Err(e);
    }

    let mut contacts: Vec<Contact> = parallel::map(near.len(), |k| {
        let (a, b) = near[k];
        contact::between(&bodies, a, b, tol)
    })
    .into_iter()
    .flatten()
    .collect();
    if let Some(e) = stop() {
        return Err(e);
    }
    let bolts = bolt::find(&bodies, &mut contacts, tol);
    let meetings = parallel::map(near.len(), |k| {
        let (a, b) = near[k];
        overlap::check(&bodies, a, b, &contacts, &bolts, tol)
    });
    if let Some(e) = stop() {
        return Err(e);
    }

    let proposals = propose::proposals(&bodies, &contacts, &bolts);
    let groups = alike::groups(&bodies, &contacts, &bolts, &proposals);
    let warnings = warn::warnings(&bodies, &contacts, &bolts, &proposals, &meetings, options);
    if let Some(e) = stop() {
        return Err(e);
    }
    Ok(Findings {
        contacts,
        bolts,
        proposals,
        groups,
        warnings,
    })
}
