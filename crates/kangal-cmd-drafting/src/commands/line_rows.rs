// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows that say how a drawn line, circle or arc looks: its type, its
//! width and its colour. Line, Circle and Arc and the properties of what
//! they made share them.

use crate::command::{Field, FieldValue};
use crate::drawing_block::{StoredLine, StoredPen};

/// The keys of the rows.
pub(super) const ROWS: &[&str] = &["f_drw_line_type", "f_drw_line_width", "f_drw_line_colour"];

const TYPES: [StoredLine; 4] = [
    StoredLine::Continuous,
    StoredLine::Dashed,
    StoredLine::Chain,
    StoredLine::Phantom,
];
const TYPE_KEYS: &[&str] = &[
    "drw_line_continuous",
    "drw_line_dashed",
    "drw_line_chain",
    "drw_line_phantom",
];

const COLOURS: [[u8; 3]; 6] = [
    [0, 0, 0],
    [110, 110, 110],
    [200, 30, 30],
    [30, 80, 200],
    [20, 130, 60],
    [200, 110, 0],
];
const COLOUR_KEYS: &[&str] = &[
    "drw_colour_black",
    "drw_colour_grey",
    "drw_colour_red",
    "drw_colour_blue",
    "drw_colour_green",
    "drw_colour_orange",
];
/// A colour that is none of these (a file another program wrote).
const COLOUR_KEYS_OTHER: &[&str] = &[
    "drw_colour_black",
    "drw_colour_grey",
    "drw_colour_red",
    "drw_colour_blue",
    "drw_colour_green",
    "drw_colour_orange",
    "drw_colour_other",
];

/// The widest line taken, mm.
const WIDEST: f64 = 10.0;

pub(super) fn fields(pen: &StoredPen) -> [Field; 3] {
    let choice = |options, selected| FieldValue::Choice { options, selected };
    let colour = COLOURS.iter().position(|c| *c == pen.color);
    [
        Field {
            key: ROWS[0],
            value: choice(
                TYPE_KEYS,
                TYPES.iter().position(|t| *t == pen.line).unwrap_or(0),
            ),
        },
        Field {
            key: ROWS[1],
            value: FieldValue::Length(pen.width),
        },
        Field {
            key: ROWS[2],
            value: match colour {
                Some(i) => choice(COLOUR_KEYS, i),
                None => choice(COLOUR_KEYS_OTHER, COLOURS.len()),
            },
        },
    ]
}

pub(super) fn set(pen: &mut StoredPen, key: &str, value: &FieldValue) {
    match value {
        FieldValue::Choice { selected, .. } if key == ROWS[0] => {
            pen.line = TYPES.get(*selected).copied().unwrap_or(pen.line);
        }
        FieldValue::Choice { selected, .. } if key == ROWS[2] => {
            pen.color = COLOURS.get(*selected).copied().unwrap_or(pen.color);
        }
        FieldValue::Length(w) if key == ROWS[1] && *w > 0.0 => pen.width = w.min(WIDEST),
        _ => {}
    }
}
