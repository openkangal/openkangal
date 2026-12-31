// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows about the corners and the size of a sweep, shared by Rib, Slot and
//! Tube or Bar (docs/design/tubes.md §2 and §3).

use crate::command::{Field, FieldValue, Pick};
use crate::doc::{PathCorner, RibMore};

const CORNER: &str = "f_sweep_corner";
const RADIUS: &str = "f_sweep_radius";
const CUTS: &str = "f_sweep_cuts";
const END_SIZE: &str = "f_sweep_end_size";
/// The box of the line that leads the size.
pub const GUIDE: &str = "f_sweep_guide";

/// The Corners list.
const CORNERS: &[&str] = &["sc_corner_refused", "sc_mitre", "sc_round", "sc_segments"];

/// The most cuts of one corner.
const MOST_CUTS: i64 = 90;

fn row(key: &'static str, value: FieldValue) -> Field {
    Field { key, value }
}

/// How the corners are made.
pub fn corner_rows(more: &RibMore) -> Vec<Field> {
    let selected = match more.corner {
        None => 0,
        Some(PathCorner::Mitre) => 1,
        Some(PathCorner::Round { .. }) => 2,
        Some(PathCorner::Segments { .. }) => 3,
    };
    let choice = FieldValue::Choice {
        options: CORNERS,
        selected,
    };
    let mut rows = vec![row(CORNER, choice)];
    match more.corner {
        Some(PathCorner::Round { radius }) => rows.push(row(RADIUS, FieldValue::Length(radius))),
        Some(PathCorner::Segments { radius, cuts }) => {
            rows.push(row(RADIUS, FieldValue::Length(radius)));
            let cuts = FieldValue::Integer {
                value: i64::from(cuts),
                min: 1,
                max: MOST_CUTS,
            };
            rows.push(row(CUTS, cuts));
        }
        _ => {}
    }
    rows
}

/// The rows under More about a size that changes; `filled` and `active`: what
/// the box of the guide shows.
pub fn size_rows(more: &RibMore, filled: Option<Pick>, active: bool) -> Vec<Field> {
    let mut rows = Vec::new();
    if more.guide.is_none() {
        let share = more.end_size.unwrap_or(1.0);
        rows.push(row(END_SIZE, FieldValue::Number(share)));
    }
    rows.push(row(GUIDE, FieldValue::Slot { filled, active }));
    rows
}

/// Is a row under More in use?
pub fn refined(more: &RibMore) -> bool {
    more.end_size.is_some() || more.guide.is_some()
}

/// Takes a row's new value; `false` when `key` is another row. `radius` is the
/// one a bend starts with.
pub fn set(more: &mut RibMore, key: &str, value: &FieldValue, radius: f64) -> bool {
    match (key, value) {
        (CORNER, FieldValue::Choice { selected, .. }) => {
            let radius = match more.corner {
                Some(PathCorner::Round { radius } | PathCorner::Segments { radius, .. }) => radius,
                _ => radius,
            };
            more.corner = match selected {
                1 => Some(PathCorner::Mitre),
                2 => Some(PathCorner::Round { radius }),
                3 => Some(PathCorner::Segments { radius, cuts: 3 }),
                _ => None,
            };
        }
        (RADIUS, FieldValue::Length(v)) => {
            if let Some(PathCorner::Round { radius } | PathCorner::Segments { radius, .. }) =
                &mut more.corner
            {
                *radius = *v;
            }
        }
        (CUTS, FieldValue::Integer { value, .. }) => {
            if let Some(PathCorner::Segments { cuts, .. }) = &mut more.corner {
                *cuts = (*value).clamp(1, MOST_CUTS) as u32;
            }
        }
        (END_SIZE, FieldValue::Number(v)) => more.end_size = (*v != 1.0).then_some(*v),
        _ => return false,
    }
    true
}
