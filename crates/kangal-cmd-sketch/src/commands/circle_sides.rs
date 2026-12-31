// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a distance to a circle or arc is measured from: its centre, the side
//! towards the other element or the side away from it
//! (docs/design/sketch-options.md).

use crate::command::{Field, FieldValue};
use crate::constrain::{measure, on_current_branch};
use crate::sketch::{ConstraintKind, Part, Ref, Sketch, SketchEntity};

/// The row of the Constraint tool.
pub(super) const ROW: &str = "constraint_circles";
/// The rows of the Constraint Definition, one per end.
const ENDS: [&str; 2] = ["f_circle_side_1", "f_circle_side_2"];
/// The choices, from the centre first (the default).
pub(super) const SIDES: [&str; 3] = ["circle_centre", "circle_near", "circle_far"];

fn is_round(sketch: &Sketch, r: &Ref) -> bool {
    r.element()
        .and_then(|id| sketch.element(id))
        .is_some_and(|e| {
            matches!(
                e.curve,
                SketchEntity::Circle { .. } | SketchEntity::Arc { .. }
            )
        })
}

fn part(side: usize) -> Part {
    match side {
        1 => Part::Curve,
        2 => Part::FarSide,
        _ => Part::Center,
    }
}

/// The end of a distance a picked circle or arc gives; `None` for anything
/// else.
pub(super) fn end(sketch: &Sketch, r: &Ref, side: usize) -> Option<Ref> {
    (r.part == Part::Curve && is_round(sketch, r)).then_some(Ref {
        part: part(side),
        ..*r
    })
}

/// The side of the circle end `r` is measured from; `None` for an end that
/// is no circle.
fn side_of(sketch: &Sketch, r: &Ref) -> Option<usize> {
    let side = match r.part {
        Part::Center => 0,
        Part::Curve => 1,
        Part::FarSide => 2,
        _ => return None,
    };
    is_round(sketch, r).then_some(side)
}

/// The circle ends of a distance, as its definition shows them.
pub(super) fn of(sketch: &Sketch, kind: &ConstraintKind) -> [Option<usize>; 2] {
    match kind {
        ConstraintKind::Distance { a, b, .. } => [side_of(sketch, a), side_of(sketch, b)],
        _ => [None, None],
    }
}

pub(super) fn rows(sides: [Option<usize>; 2]) -> impl Iterator<Item = Field> {
    ENDS.into_iter().zip(sides).filter_map(|(key, side)| {
        Some(Field {
            key,
            value: FieldValue::Choice {
                options: &SIDES,
                selected: side?,
            },
        })
    })
}

/// The distance with the end of row `key` on another side, measured on the
/// sketch as it stands; `None` when `key` is no such row.
pub(super) fn switched(
    sketch: &Sketch,
    kind: &ConstraintKind,
    key: &str,
    side: usize,
) -> Option<ConstraintKind> {
    let at = ENDS.iter().position(|k| *k == key)?;
    of(sketch, kind)[at]?;
    let mut kind = kind.clone();
    if let ConstraintKind::Distance { a, b, .. } = &mut kind {
        [a, b][at].part = part(side);
    }
    let mut kind = on_current_branch(sketch, kind);
    let value = measure(sketch, &kind)?;
    kind.set_value(value);
    Some(kind)
}
