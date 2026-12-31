// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a layup makes of the body it goes into, as the update will make it.

use crate::body::{Body, Failure};
use crate::command::Cx;
use crate::doc::FeatureId;
use crate::layup::{resolve, tool, Laid, Layup};
use kangal_kernel::brep::Solid;

/// The plies, and the body with them.
pub(super) fn with_body(
    cx: &Cx,
    editing: Option<FeatureId>,
    data: &Layup,
    input: Option<&Body>,
) -> Result<(Laid, Body), Failure> {
    let body_of = |f: FeatureId| cx.build.body(cx.build.home(f));
    let me = editing.unwrap_or(FeatureId(0));
    let laid = resolve(&cx.doc, &cx.build, data, me, &body_of)?;
    let empty = || Body::new(Solid::default(), Vec::new());
    if !data.solid {
        return Ok((laid, input.cloned().unwrap_or_else(empty)));
    }
    let plies = tool(&laid, me)?;
    let Some(body) = input else {
        return Ok((laid, plies));
    };
    let unite = kangal_kernel::boolean::Operation::Unite;
    let whole = crate::body::combine(&cx.doc, unite, body, &plies)?;
    Ok((laid, whole.ok_or("err_bool_result")?))
}
