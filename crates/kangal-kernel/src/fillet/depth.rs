// SPDX-License-Identifier: AGPL-3.0-or-later
//! How deep the tools of a fillet reach (docs/design/fillet.md §2).

use super::{fillet_at_depth, FilletError, FilletFace};
use crate::boolean::BooleanError;
use crate::brep::{EdgeId, Solid};
use crate::tool_reach::{at_some_reach, Refusal};

/// How far a tool reaches past the faces beside its edge, in radii.
pub(super) const DEPTHS: [f64; 3] = [0.5, 0.1, 0.02];

/// The boolean frame for lines and circles (see the module docs).
pub(super) fn fillet_analytic(
    solid: &Solid,
    list: &[EdgeId],
    radius: f64,
    ridge: bool,
) -> Result<(Solid, Vec<FilletFace>), FilletError> {
    let attempt = |depth| fillet_at_depth(solid, list, radius, depth, ridge);
    at_some_reach(DEPTHS, attempt, |e| match e {
        FilletError::Boolean(BooleanError::Stopped) => Refusal::Final,
        FilletError::DoesNotFit { .. } => Refusal::Named,
        FilletError::Boolean(_)
        | FilletError::InvalidResult(_)
        | FilletError::Unsupported { .. } => Refusal::Reach,
        _ => Refusal::Final,
    })
}
