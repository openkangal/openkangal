// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the Part Design feature dialogs share (docs/design/features.md §11):
//! what the dialog's values make now ([`Outcome`]), the note row that says why
//! they cannot make the feature, and writing the feature into the document
//! ([`commit`]).
//!
//! The rules: an input that is still missing is said on OK only (an empty
//! selection is never an error while the dialog is open); values that cannot
//! make the feature now are said in the note row while the dialog is open and
//! refuse OK with the same reason (the dialog keeps its values, as after an
//! update error). A feature that was made at OK and fails later because
//! something before it changed stays in the tree as failed.

use crate::body::Failure;
use crate::command::{Cx, Field, FieldValue};
use crate::doc::{FeatureId, FeatureKind};
use crate::i18n::Lang;

/// What a feature dialog's values make now.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome<T> {
    /// An input is still missing; the i18n key OK says. Nothing is shown
    /// while the dialog is open.
    Missing(&'static str),
    /// The values cannot make the feature: why, shown in the note row and
    /// refused at OK.
    Failed(Failure),
    /// What the values make (the preview, or what OK writes).
    Made(T),
    /// What the values make, and what the note row says about it: OK takes
    /// it, the feature will carry the warning (it changes nothing).
    Noted(T, Failure),
}

impl<T> Outcome<T> {
    /// What OK says: the result, or the i18n key of why there is none.
    pub fn ready(&self) -> Result<&T, &'static str> {
        match self {
            Outcome::Missing(key) => Err(key),
            Outcome::Failed(failure) => Err(failure.key),
            Outcome::Made(t) | Outcome::Noted(t, _) => Ok(t),
        }
    }

    /// The result, if the values make one.
    pub fn made(&self) -> Option<&T> {
        self.ready().ok()
    }

    /// What the note row says: why the values cannot make the feature (not a
    /// missing input), or what is to be known of what they make.
    pub fn failure(&self) -> Option<&Failure> {
        match self {
            Outcome::Failed(failure) | Outcome::Noted(_, failure) => Some(failure),
            _ => None,
        }
    }

    pub fn map<U>(self, f: impl FnOnce(T) -> U) -> Outcome<U> {
        match self {
            Outcome::Missing(key) => Outcome::Missing(key),
            Outcome::Failed(failure) => Outcome::Failed(failure),
            Outcome::Made(t) => Outcome::Made(f(t)),
            Outcome::Noted(t, note) => Outcome::Noted(f(t), note),
        }
    }

    /// The values made `T`, or failed for the reason `result` gives.
    pub fn of(result: Result<T, Failure>) -> Outcome<T> {
        match result {
            Ok(t) => Outcome::Made(t),
            Err(failure) => Outcome::Failed(failure),
        }
    }

    /// The values made `T`, with or without a note ([`body_takes`]), or
    /// failed for the reason `result` gives.
    pub fn noted(result: Result<(T, Option<Failure>), Failure>) -> Outcome<T> {
        match result {
            Ok((t, None)) => Outcome::Made(t),
            Ok((t, Some(note))) => Outcome::Noted(t, note),
            Err(failure) => Outcome::Failed(failure),
        }
    }
}

/// The note row `key` (a [`FieldValue::Text`], read with
/// `Session::field_text`), present only while the values cannot make the
/// feature. Every feature dialog says why through it.
pub fn note_row(key: &'static str, failure: Option<&Failure>) -> Option<Field> {
    failure.map(|_| Field {
        key,
        value: FieldValue::Text,
    })
}

/// The text of the note row `key` of a dialog whose note is `note_key`.
pub fn note_text(key: &str, note_key: &str, failure: Option<&Failure>, lang: Lang) -> String {
    match failure {
        Some(failure) if key == note_key => failure.text(lang),
        _ => String::new(),
    }
}

/// Does the body before the feature take `tool` as the update will combine them
/// (adds: unite, else subtract)? The dialog of a feature that adds or removes
/// material asks it, so its note and OK say what the update would (a hole whose
/// tool was made but that the kernel could not cut was offered for OK and then
/// failed in the tree). `empty`: the message of a removal that leaves no
/// material. Faces of a new feature are named as it will be (`base.N`). A
/// removal with no material before it (an empty body) is refused here, at OK,
/// not added to fail in the tree, unless it is the body's first
/// material: then it begins a body of negative material
/// (`build::body_sign`), and in such a body a removal unites and an addition
/// cuts. The answer is the warning the feature will carry: that it changes
/// nothing.
pub fn body_takes(
    cx: &Cx,
    editing: Option<FeatureId>,
    base: &str,
    adds: bool,
    empty: &'static str,
    tool: &crate::body::Body,
) -> Result<Option<Failure>, Failure> {
    use kangal_kernel::boolean::Operation;
    let body = editing
        .and_then(|e| cx.doc.body_of(e))
        .or_else(|| cx.doc.in_work_body());
    let sign = body.and_then(|b| crate::build::body_sign(&cx.doc, b, editing));
    let negative = sign == Some(false);
    let Some(input) = cx.build.input(&cx.doc, editing) else {
        return match (adds, sign) {
            (true, Some(false)) => Err("err_negative_no_body".into()),
            (true, _) | (false, None) => Ok(None),
            (false, Some(_)) => Err(no_body(base).into()),
        };
    };
    let op = if adds == negative {
        Operation::Subtract
    } else {
        Operation::Unite
    };
    let mut note = None;
    match crate::effect::noted(&cx.doc, op, &input, tool, &mut note) {
        Ok(Some(_)) => Ok(note),
        Ok(None) if negative => Err("err_bool_result".into()),
        Ok(None) => Err(if adds { "err_bool_result" } else { empty }.into()),
        Err(failure) => Err(named_as_to_come(cx, editing, base, failure)),
    }
}

/// The message of a removal `base` with no material to remove.
fn no_body(base: &str) -> &'static str {
    match base {
        "Pocket" => "err_pocket_no_body",
        "Groove" => "err_groove_no_body",
        "Hole" => "err_hole_no_body",
        "Slot" => "err_slot_no_body",
        "RemovedMultiSections" => "err_ms_no_body",
        _ => "err_remove_no_body",
    }
}

/// `failure` of a dialog's feature with the faces of a feature not added
/// yet (`FeatureId(0)`) named as it will be (`base.N`), not "#0" (a
/// new pattern's copies).
pub fn named_as_to_come(
    cx: &Cx,
    editing: Option<FeatureId>,
    base: &str,
    mut failure: Failure,
) -> Failure {
    use crate::body::Word;
    if editing.is_none() {
        let name = cx.doc.name_to_come(base);
        for word in failure.detail.iter_mut().flat_map(|d| d.0.iter_mut()) {
            match word {
                Word::Face { id, feature, .. } if *id == FeatureId(0) => {
                    feature.clone_from(&name);
                }
                Word::Feature { id, name: n } if *id == FeatureId(0) => n.clone_from(&name),
                _ => {}
            }
        }
    }
    failure
}

/// Writes a dialog's feature into the document as one undo step: redefines
/// `editing`, or adds a new feature named `base.N`; then selects only it.
/// Every feature dialog's OK ends here.
pub fn commit(cx: &mut Cx, editing: Option<FeatureId>, base: &str, kind: FeatureKind) -> FeatureId {
    commit_with(cx, editing, base, |_| kind)
}

/// [`commit`], where `make` runs first inside the same undo step and gives
/// the feature (a hole adds or moves its positioning sketch there).
pub fn commit_with(
    cx: &mut Cx,
    editing: Option<FeatureId>,
    base: &str,
    make: impl FnOnce(&mut Cx) -> FeatureKind,
) -> FeatureId {
    cx.doc.checkpoint();
    let kind = make(cx);
    let id = match editing {
        Some(id) => {
            if let Some(f) = cx.doc.feature_mut(id) {
                f.kind = kind;
            }
            id
        }
        None => cx.doc.add(base, kind),
    };
    cx.select_only(id);
    cx.committed = Some(id);
    id
}
