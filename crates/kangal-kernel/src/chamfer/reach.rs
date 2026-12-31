// SPDX-License-Identifier: AGPL-3.0-or-later
//! How far the tools of a chamfer reach (docs/design/chamfer.md §2).

use super::{chamfer_at_reach, ChamferError, ChamferFace, ChamferSpec};
use crate::boolean::BooleanError;
use crate::brep::{EdgeId, Solid};
use crate::tool_reach::{at_some_reach, Refusal};

/// Parts of the longest reach, which is half the shorter length behind the
/// edge and a fifth of it beyond the ends of the chamfer line.
const REACHES: [f64; 3] = [1.0, 0.2, 0.04];

/// The boolean frame for lines and circles (see the module docs).
pub(super) fn chamfer_analytic(
    solid: &Solid,
    list: &[EdgeId],
    spec: &ChamferSpec,
) -> Result<(Solid, Vec<ChamferFace>), ChamferError> {
    let attempt = |reach| chamfer_at_reach(solid, list, spec, reach);
    at_some_reach(REACHES, attempt, |e| match e {
        ChamferError::Boolean(BooleanError::Stopped) => Refusal::Final,
        ChamferError::DoesNotFit { .. } => Refusal::Named,
        ChamferError::Boolean(_)
        | ChamferError::InvalidResult(_)
        | ChamferError::Unsupported { .. } => Refusal::Reach,
        _ => Refusal::Final,
    })
}
