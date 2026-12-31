// SPDX-License-Identifier: AGPL-3.0-or-later
//! Faces a thickness ignores (docs/design/thickness.md §6a): left out of the
//! solid before its faces move, the faces beside them carried on until they
//! meet. A round between two faces that move by different amounts, or one
//! thinner than a negative thickness, does not stand in the way then.

use super::ThicknessError;
use crate::brep::{FaceId, Solid};
use crate::defeature::{self, HealedFace};
use crate::shell;

/// The solid without its ignored faces and, for each of its faces, the input
/// face it is.
pub(super) fn without(
    solid: &Solid,
    ignored: &[FaceId],
) -> Result<(Solid, Vec<FaceId>), ThicknessError> {
    if ignored.is_empty() {
        return Ok((solid.clone(), (0..solid.faces.len()).collect()));
    }
    if let Ok(strips) = shell::remove_faces(solid, ignored) {
        return Ok((strips.solid, strips.faces));
    }
    let refuse = || ThicknessError::CannotIgnore {
        faces: ignored.to_vec(),
    };
    let healed = defeature::remove_faces(solid, ignored).map_err(|_| refuse())?;
    let from = healed.faces.iter().map(|f| match f {
        HealedFace::Input { face, .. } => Some(*face),
        _ => None,
    });
    let from: Vec<FaceId> = from.collect::<Option<_>>().ok_or_else(refuse)?;
    // A face that came apart would answer to one name twice.
    let mut once = from.clone();
    once.sort_unstable();
    once.dedup();
    if once.len() != from.len() {
        return Err(refuse());
    }
    Ok((healed.solid, from))
}
