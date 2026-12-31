// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where a referenced face, edge or vertex lies: on the body the feature is
//! applied to, or on another body of the part (features.md §12).
//!
//! A feature reads the axis, direction, plane or point of a face of any
//! body, not only of its own: a shaft of Body.2 turns about a bore of
//! PartBody. The body before the feature is asked first; a name it does not
//! hold is looked up where the features that made it are now.

use super::{BodyState, Build};
use crate::body::Body;
use crate::doc::{Document, FeatureId};
use crate::naming::{SubName, SubRef};
use std::ops::Deref;
use std::sync::Arc;

/// The body a name was found on.
pub enum Holder<'a> {
    /// The body before the feature.
    Input(&'a Body),
    /// Another body of the part.
    Other(Arc<Body>),
}

impl Deref for Holder<'_> {
    type Target = Body;

    fn deref(&self) -> &Body {
        match self {
            Holder::Input(b) => b,
            Holder::Other(b) => b,
        }
    }
}

/// The features that made the faces of `name`.
fn makers(name: &SubName) -> Vec<FeatureId> {
    crate::doc::Reference::Sub(name.clone()).features()
}

/// The face, edge or vertex `name` at the place of `feature` in the update,
/// with the body it lies on. `input` is the body before the feature;
/// `feature` one that is not in the document is being made in the In Work
/// Object's body.
pub fn locate<'a>(
    doc: &Document,
    built: &Build,
    input: Option<&'a Body>,
    feature: Option<FeatureId>,
    name: &SubName,
) -> Result<(Holder<'a>, SubRef), &'static str> {
    if let Some(body) = input {
        match body.resolve(name) {
            Ok(sub) => return Ok((Holder::Input(body), sub)),
            Err("err_ref_missing") => {}
            Err(key) => return Err(key),
        }
    }
    // A face of the feature's own body that `input` does not hold is gone,
    // or comes later: the finished body must not answer for it.
    let own = match feature.filter(|&f| doc.feature(f).is_some()) {
        Some(f) => doc.body_of(f),
        None => doc.in_work_body(),
    };
    let mut error = "err_ref_missing";
    for maker in makers(name) {
        for place in places(doc, built, maker) {
            if Some(place) == own {
                continue;
            }
            let Some(body) = built.at_hand(place) else {
                continue;
            };
            match body.resolve(name) {
                Ok(sub) => return Ok((Holder::Other(body), sub)),
                Err(key) => error = key,
            }
        }
    }
    Err(error)
}

/// The bodies that may hold what `feature` made: the one that shows it now
/// (its body, or the one that body was operated into), then its own.
fn places(doc: &Document, built: &Build, feature: FeatureId) -> Vec<FeatureId> {
    let mut out = vec![built.home(feature)];
    out.extend(doc.body_of(feature).filter(|b| *b != out[0]));
    out
}

/// The bodies `kind`'s references may look at, as they are at this point of
/// the update ([`Build::reads`]).
pub(super) fn reads(
    doc: &Document,
    built: &Build,
    bodies: &[BodyState],
    inputs: &[FeatureId],
) -> Vec<BodyState> {
    let mut out: Vec<BodyState> = Vec::new();
    for &d in inputs {
        for place in places(doc, built, d) {
            if out.iter().all(|r| r.0 != place) {
                out.extend(bodies.iter().find(|b| b.0 == place).cloned());
            }
        }
    }
    out
}

impl Build {
    /// The solid of `body` a feature reads: during the update as it is at
    /// the feature's place, afterwards the finished one.
    fn at_hand(&self, body: FeatureId) -> Option<Arc<Body>> {
        match self.reads.iter().find(|r| r.0 == body) {
            Some((_, state)) => state.clone(),
            None => self.body(body),
        }
    }
}
