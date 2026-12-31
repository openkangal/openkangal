// SPDX-License-Identifier: AGPL-3.0-or-later
//! The row of Constraint Definition that says what a length on an arc
//! measures: along the arc, or straight between its ends
//! (docs/design/sketch-dimensions.md).

use crate::command::{Field, FieldValue};
use crate::sketch::{ConstraintKind, ElementId, Part, Ref, Sketch, SketchEntity};

pub(super) const ROW: &str = "f_arc_measure";
const WAYS: [&str; 2] = ["f_arc_along", "f_arc_chord"];

/// The arc a length measures and how (an index into [`WAYS`]); `None` for
/// every other dimension.
pub(super) fn of(sketch: &Sketch, kind: &ConstraintKind) -> Option<(ElementId, usize)> {
    let (id, way) = match kind {
        ConstraintKind::Length { line, .. } => (line.element()?, 0),
        ConstraintKind::Distance { a, b, .. } | ConstraintKind::DirectedDistance { a, b, .. } => {
            let ends = [(a.part, b.part), (b.part, a.part)].contains(&(Part::Start, Part::End));
            if !ends || a.element() != b.element() {
                return None;
            }
            (a.element()?, 1)
        }
        _ => return None,
    };
    let arc = matches!(sketch.element(id)?.curve, SketchEntity::Arc { .. });
    arc.then_some((id, way))
}

pub(super) fn row(arc: Option<(ElementId, usize)>) -> Option<Field> {
    arc.map(|(_, selected)| Field {
        key: ROW,
        value: FieldValue::Choice {
            options: &WAYS,
            selected,
        },
    })
}

/// The dimension measured the way chosen in row `key`, its value still to be
/// taken from the geometry; `None` when that changes nothing.
pub(super) fn switched(
    arc: Option<(ElementId, usize)>,
    key: &str,
    selected: usize,
) -> Option<ConstraintKind> {
    let (id, way) = arc.filter(|_| key == ROW)?;
    if way == selected {
        return None;
    }
    Some(match selected {
        0 => ConstraintKind::Length {
            line: Ref::curve(id),
            value: 0.0,
        },
        _ => ConstraintKind::Distance {
            a: Ref::start(id),
            b: Ref::end(id),
            value: 0.0,
            side: 1,
        },
    })
}
