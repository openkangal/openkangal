// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a feature without a tool of its own did to its body, as solids: a
//! shell, a thickness, a draft or a body joined to it (docs/design/
//! pattern-copies.md, section "Shells, drafts and joined bodies"). With the
//! body A before and B after it, what it took is `A - B` and what it added
//! `B - A`; a copy takes the first away and then adds the second.

use super::{Piece, What};
use crate::body::{self, Body, Failure};
use crate::build::Build;
use crate::doc::{Document, FeatureId, FeatureKind};
use kangal_kernel::boolean::Operation;
use kangal_kernel::transform::Transform;
use std::sync::Arc;

/// Is a feature of this kind copied by what it changed?
pub(super) fn by_change(kind: &FeatureKind) -> bool {
    kind.is_face_dress_up() || kind.boolean().is_some()
}

/// The body right after `feature`: what the next feature of its body started
/// from, or the body as it is now.
fn after(doc: &Document, built: &Build, feature: FeatureId) -> Option<Arc<Body>> {
    let body = doc.body_of(feature)?;
    let at = built.inputs.iter().position(|i| i.0 == feature)?;
    let next = built.inputs[at + 1..]
        .iter()
        .find(|i| doc.body_of(i.0) == Some(body));
    match next {
        Some((_, input)) => input.clone(),
        None => built.body(body),
    }
}

/// What `feature` took away and what it added, as two pieces of a pattern.
/// `None` when the body before or after it is not known, or both are one.
pub(super) fn pieces(
    doc: &Document,
    built: &Build,
    feature: FeatureId,
) -> Result<Option<Vec<Piece>>, Failure> {
    let before = built.input(doc, Some(feature));
    let Some((before, after)) = before.zip(after(doc, built, feature)) else {
        return Ok(None);
    };
    let took = body::combine(doc, Operation::Subtract, &before, &after)?;
    let added = body::combine(doc, Operation::Subtract, &after, &before)?;
    let pieces: Vec<Piece> = [(took, false), (added, true)]
        .into_iter()
        .filter_map(|(tool, adds)| {
            Some(Piece {
                source: feature,
                at: Transform::identity(),
                what: What::Tool {
                    tool: Arc::new(tool?),
                    adds,
                },
            })
        })
        .collect();
    Ok((!pieces.is_empty()).then_some(pieces))
}
