// SPDX-License-Identifier: AGPL-3.0-or-later
//! A size the sketch has already by its others (docs/design/sketch-options.md,
//! "A size too many"): made read-only, so that the sketch stays solvable, or
//! kept as a size when the person wants it so.

use crate::auto_constraint;
use crate::command::{Field, FieldValue};
use crate::sketch::{ConstraintId, ConstraintMode, Sketch};

/// The row of the Constraint tool and of the constraint dialog.
pub(super) const ROW: &str = "constraint_surplus";
/// Read-only first, the default: what scripts get without being asked.
const KINDS: [&str; 2] = ["surplus_read_only", "surplus_size"];

pub(super) fn row(as_size: bool) -> Field {
    Field {
        key: ROW,
        value: FieldValue::Choice {
            options: &KINDS,
            selected: usize::from(as_size),
        },
    }
}

/// Whether the size `id` says what the other constraints say already, or
/// something they do not allow. A constraint without a value is none.
pub(super) fn is_one(sketch: &Sketch, id: ConstraintId) -> bool {
    let c = sketch.constraint(id);
    c.is_some_and(|c| c.kind.value().is_some() && c.drives())
        && auto_constraint::adds_blame(sketch, id)
}

/// Makes the size `id` read-only, or a size again.
pub(super) fn set(sketch: &mut Sketch, id: ConstraintId, as_size: bool) {
    if let Some(c) = sketch.constraints.iter_mut().find(|c| c.id == id) {
        c.mode = match as_size {
            true => ConstraintMode::Driving,
            false => ConstraintMode::Reference,
        };
    }
}
