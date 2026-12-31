// SPDX-License-Identifier: AGPL-3.0-or-later
//! Boolean operations between bodies and the sign of a body
//! (docs/design/features.md §12).

use crate::body::{Body, Failure};
use crate::doc::{BooleanOp, Document, FeatureId, FeatureKind};
use crate::effect;
use kangal_kernel::boolean::Operation;

/// The sign of the material of `body` from its features before `before` (all of
/// them for `None`): the first feature that adds or removes material sets it.
/// `Some(true)` positive, `Some(false)` negative (a body begun with a pocket
/// holds the removed material), `None` while no such feature comes
/// first. A boolean gives positive material.
#[doc(hidden)]
pub fn body_sign(doc: &Document, body: FeatureId, before: Option<FeatureId>) -> Option<bool> {
    doc.members(body)
        .into_iter()
        .take_while(|&m| Some(m) != before)
        .filter_map(|m| doc.feature(m))
        .find_map(|f| material_sign(&f.kind))
}

/// Whether a feature adds material (`Some(true)`), removes it (`Some(false)`) or
/// neither (`None`): the features with a tool of material
/// ([`crate::pattern::tool_sign`]), a boolean, which adds, and a sheet, which is
/// material whatever begins it: a hole in one is cut. The same split as the
/// update's `adds`: a body begun with a Close Surface is positive, and a Pocket after
/// it removes.
pub(crate) fn material_sign(kind: &FeatureKind) -> Option<bool> {
    let adds = kind.boolean().is_some() || crate::sheet_metal::is_sheet(kind);
    crate::pattern::tool_sign(kind).or(adds.then_some(true))
}

/// Does `body` hold negative material ([`body_sign`])?
pub(crate) fn negative_body(doc: &Document, body: FeatureId) -> bool {
    body_sign(doc, body, None) == Some(false)
}

/// A boolean feature's result: the target body `input` combined with the
/// operated body `tool` (docs/design/features.md §12). `note` says when that
/// changed nothing.
#[doc(hidden)]
pub fn combine_bodies(
    doc: &Document,
    op: BooleanOp,
    input: Option<&Body>,
    tool: Option<&Body>,
    negative: bool,
    note: &mut Option<Failure>,
) -> Result<Body, Failure> {
    let tool = tool.ok_or("err_bool_body_empty")?;
    // An operated body of negative material (measured): Assemble and
    // Remove take it out of the target, Add leaves the target as it is.
    if negative {
        let input = input.ok_or("err_remove_no_body")?;
        return match op {
            BooleanOp::Add => {
                *note = Some("warn_adds_removed_body".into());
                Ok(input.clone())
            }
            BooleanOp::Assemble | BooleanOp::Remove => {
                effect::noted(doc, Operation::Subtract, input, tool, note)?
                    .ok_or_else(|| "err_remove_empty".into())
            }
            BooleanOp::Intersect => effect::noted(doc, Operation::Intersect, input, tool, note)?
                .ok_or_else(|| "err_intersect_empty".into()),
        };
    }
    let (operation, no_body, empty) = match op {
        // Assemble of positive material: as Add.
        BooleanOp::Add | BooleanOp::Assemble => (Operation::Unite, "", "err_bool_result"),
        BooleanOp::Remove => (
            Operation::Subtract,
            "err_remove_no_body",
            "err_remove_empty",
        ),
        BooleanOp::Intersect => (
            Operation::Intersect,
            "err_intersect_no_body",
            "err_intersect_empty",
        ),
    };
    match input {
        None if operation == Operation::Unite => Ok(tool.clone()),
        None => Err(no_body.into()),
        Some(body) => effect::noted(doc, operation, body, tool, note)?.ok_or_else(|| empty.into()),
    }
}
