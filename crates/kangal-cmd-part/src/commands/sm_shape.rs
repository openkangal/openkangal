// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rows of Wall On Edge and Flange (docs/design/sheetmetal-walls.md): a wall
//! up to a face, its angle by a face, and its leaning ends.

use crate::command::{Cx, Field, FieldValue, Pick, SelItem};
use crate::sheet_metal::{SmAngleBy, SmEnds, SmUpTo};

pub(super) const UP_TO: &str = "f_sm_up_to";
pub(super) const UP_TO_FACE: &str = "f_sm_up_to_face";
const UP_TO_OFFSET: &str = "f_sm_up_to_offset";
pub(super) const ANGLE_BY: &str = "f_sm_angle_by";
pub(super) const ANGLE_FACE: &str = "f_sm_angle_by_face";
const ANGLE_WAY: &str = "f_sm_angle_by_way";
const ANGLE_WAYS: &[&str] = &["sm_angle_parallel", "sm_angle_square"];
const ENDS: &str = "f_sm_ends";
const END_START: &str = "f_sm_end_start";
const END_END: &str = "f_sm_end_end";

fn row(key: &'static str, value: FieldValue) -> Field {
    Field { key, value }
}

/// What a box of one face shows.
pub(super) fn shown(cx: &Cx, face: Option<&crate::doc::Reference>) -> Option<Pick> {
    face.map(|r| crate::transformation::pick_of(cx, r))
}

/// Up to a face: ticked, its box and the offset.
pub(super) fn up_to_rows(x: &Option<SmUpTo>, filled: Option<Pick>, active: bool) -> Vec<Field> {
    let mut rows = vec![row(UP_TO, FieldValue::Bool(x.is_some()))];
    if let Some(x) = x {
        rows.push(row(UP_TO_FACE, FieldValue::Slot { filled, active }));
        rows.push(row(UP_TO_OFFSET, FieldValue::Length(x.offset)));
    }
    rows
}

/// The angle by a face: ticked, its box, and which way the wall stands to it.
pub(super) fn angle_rows(x: &Option<SmAngleBy>, filled: Option<Pick>, active: bool) -> Vec<Field> {
    let mut rows = vec![row(ANGLE_BY, FieldValue::Bool(x.is_some()))];
    if let Some(x) = x {
        rows.push(row(ANGLE_FACE, FieldValue::Slot { filled, active }));
        rows.push(row(
            ANGLE_WAY,
            FieldValue::Choice {
                options: ANGLE_WAYS,
                selected: usize::from(x.square),
            },
        ));
    }
    rows
}

/// The leaning ends: ticked, and the two angles.
pub(super) fn end_rows(x: &Option<SmEnds>) -> Vec<Field> {
    let mut rows = vec![row(ENDS, FieldValue::Bool(x.is_some()))];
    if let Some(x) = x {
        rows.push(row(END_START, FieldValue::Angle(x.start)));
        rows.push(row(END_END, FieldValue::Angle(x.end)));
    }
    rows
}

/// Takes a value of one of the rows but the boxes.
pub(super) fn set_up_to(x: &mut Option<SmUpTo>, key: &str, value: &FieldValue) {
    match (key, value) {
        (UP_TO, FieldValue::Bool(on)) => {
            *x = on.then(|| {
                x.take().unwrap_or(SmUpTo {
                    face: None,
                    offset: 0.0,
                })
            });
        }
        (UP_TO_OFFSET, FieldValue::Length(v)) => {
            if let Some(x) = x {
                x.offset = *v;
            }
        }
        _ => {}
    }
}

pub(super) fn set_angle_by(x: &mut Option<SmAngleBy>, key: &str, value: &FieldValue) {
    match (key, value) {
        (ANGLE_BY, FieldValue::Bool(on)) => {
            *x = on.then(|| {
                x.take().unwrap_or(SmAngleBy {
                    face: None,
                    square: false,
                })
            });
        }
        (ANGLE_WAY, FieldValue::Choice { selected, .. }) => {
            if let Some(x) = x {
                x.square = *selected == 1;
            }
        }
        _ => {}
    }
}

pub(super) fn set_ends(x: &mut Option<SmEnds>, key: &str, value: &FieldValue) {
    match (key, value, x.as_mut()) {
        (ENDS, FieldValue::Bool(on), _) => {
            // A tenth of the way in from square, to be seen at once.
            let lean = -10.0_f64.to_radians();
            let new = SmEnds {
                start: lean,
                end: lean,
            };
            *x = on.then(|| x.unwrap_or(new));
        }
        (END_START, FieldValue::Angle(v), Some(x)) => x.start = *v,
        (END_END, FieldValue::Angle(v), Some(x)) => x.end = *v,
        _ => {}
    }
}

/// The face or plane a click puts into a box; the same one again empties it.
pub(super) fn take(face: &mut Option<crate::doc::Reference>, item: &SelItem) {
    if let Some(new) = crate::transformation::reference_of(item) {
        *face = match face.as_ref() == Some(&new) {
            true => None,
            false => Some(new),
        };
    }
}
