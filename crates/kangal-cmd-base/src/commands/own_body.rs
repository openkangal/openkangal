// SPDX-License-Identifier: AGPL-3.0-or-later
//! The body an operation works on: the one it is in or edits, and refusing
//! what belongs to another body or to one already used up.

use crate::body::{Detail, Failure, Word};
use crate::command::Cx;
use crate::doc::FeatureId;
use crate::naming::SubName;

/// The body the feature is applied to: the one of the feature being
/// redefined, or the In Work Object's body for a new one.
pub fn body(cx: &Cx, editing: Option<FeatureId>) -> Option<FeatureId> {
    match editing {
        Some(id) => cx.doc.body_of(id),
        None => cx.doc.in_work_body(),
    }
}

/// Does a pick on a face, edge or vertex of `owner`'s result lie on the
/// body the feature is applied to (as shown)? A dress-up never takes another
/// body's faces (features.md §12).
pub fn on_own_body(cx: &Cx, editing: Option<FeatureId>, owner: FeatureId) -> bool {
    match body(cx, editing) {
        Some(body) => cx.build.home(owner) == cx.build.home(body),
        None => false,
    }
}

/// A pick the body the feature is applied to cannot hold: that body is
/// operated by a boolean (Body.3 in work after Intersect.1 consumed it), and
/// the face or edge exists only in the boolean's result, which is shown
/// instead of the body's own solid. Without this the feature would fail as a
/// lost reference; the note names the body and the boolean. Faces of the
/// body's own features that survive in the result are taken.
pub fn not_in_consumed_body(
    cx: &Cx,
    editing: Option<FeatureId>,
    name: &SubName,
) -> Option<Failure> {
    let body = body(cx, editing)?;
    let boolean = cx.doc.operated_by(body)?;
    if cx
        .build
        .body(body)
        .is_some_and(|solid| solid.resolve(name).is_ok())
    {
        return None;
    }
    let named = |id: FeatureId| Word::Feature {
        id,
        name: cx
            .doc
            .feature(id)
            .map(|f| f.name.clone())
            .unwrap_or_default(),
    };
    Some(Failure {
        key: "err_in_work_consumed",
        detail: Some(Detail(vec![
            named(body),
            Word::Key("w_consumed_by"),
            named(boolean),
        ])),
    })
}
