// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of Deform by a cage (docs/design/surface-options.md §22): the
//! point chosen, by its number or by a click on it in the view, and how far
//! it is moved. A point is dragged in the view too.

use crate::command::{Field, FieldValue};
use crate::shaping::{Deform, Hold, MOST_ON_SIDE};
use glam::DVec3;

const MOVES: [&str; 3] = ["f_deform_cage_x", "f_deform_cage_y", "f_deform_cage_z"];
const POINT: &str = "f_deform_cage_point";
const SIDES: [&str; 3] = [
    "f_deform_cage_count_x",
    "f_deform_cage_count_y",
    "f_deform_cage_count_z",
];
const LOCAL: &str = "f_deform_cage_local";
const HOLD: &str = "f_deform_hold";

fn row(key: &'static str, value: FieldValue) -> Field {
    Field { key, value }
}

pub(super) fn values(x: &Deform, chosen: usize) -> Vec<Field> {
    let mut rows = vec![row(
        POINT,
        FieldValue::Integer {
            value: chosen as i64 + 1,
            min: 1,
            max: x.cage_points() as i64,
        },
    )];
    let by = x.cage_at(chosen);
    rows.extend((MOVES.into_iter().zip(by)).map(|(key, v)| row(key, FieldValue::Length(v))));
    rows.extend((SIDES.into_iter().zip(x.cage_sides)).map(|(key, n)| {
        let value = FieldValue::Integer {
            value: n as i64,
            min: 2,
            max: MOST_ON_SIDE as i64,
        };
        row(key, value)
    }));
    if x.cage_sides.iter().any(|n| *n > 4) {
        rows.push(row(LOCAL, FieldValue::Bool(x.cage_local)));
    }
    if !x.held.is_empty() {
        let selected = Hold::ALL.iter().position(|h| *h == x.hold);
        let options = Hold::LABELS;
        let selected = selected.unwrap_or(0);
        rows.push(row(HOLD, FieldValue::Choice { options, selected }));
        rows.push(row("f_deform_radius", FieldValue::Length(x.radius)));
    }
    rows
}

/// Takes a row's value; whether it was one of the cage's.
pub(super) fn set(x: &mut Deform, chosen: &mut usize, key: &str, value: &FieldValue) -> bool {
    match value {
        FieldValue::Integer { value, .. } if key == POINT => {
            *chosen = (value - 1).clamp(0, x.cage_points() as i64 - 1) as usize;
            true
        }
        FieldValue::Integer { value, .. } => {
            let Some(k) = SIDES.iter().position(|s| *s == key) else {
                return false;
            };
            let n = (*value).clamp(2, MOST_ON_SIDE as i64) as usize;
            if n != x.cage_sides[k] {
                x.cage_sides[k] = n;
                // The moves belong to numbers of another cage.
                x.cage.clear();
                *chosen = 0;
            }
            true
        }
        FieldValue::Bool(v) if key == LOCAL => {
            x.cage_local = *v;
            true
        }
        FieldValue::Choice { selected, .. } if key == HOLD => {
            x.hold = Hold::ALL.get(*selected).copied().unwrap_or_default();
            true
        }
        FieldValue::Length(v) => {
            let Some(k) = MOVES.iter().position(|m| *m == key) else {
                return false;
            };
            let mut by = x.cage_at(*chosen);
            by[k] = *v;
            x.set_cage(*chosen, by);
            true
        }
        _ => false,
    }
}

/// Moves a point dragged in the view.
pub(super) fn drag(x: &mut Deform, n: usize, by: DVec3) {
    let to = DVec3::from_array(x.cage_at(n)) + by;
    x.set_cage(n, to.to_array());
}
