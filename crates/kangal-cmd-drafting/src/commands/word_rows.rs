// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of Drawing Style that say how values are written on the whole
//! drawing (docs/design/shop-notes.md): decimals, decimal sign, inches too,
//! the usual arrow, the ends of extension lines.

use super::dim_rows::{choice, flag, DECIMALS};
use crate::command::{Field, FieldValue};
use crate::drawing_dim::StoredArrow;
use crate::drawing_dim_look::MAX_DECIMALS;
use crate::drawing_words::DrawingWords;

const GAP: &str = "f_drw_words_gap";
const OVERRUN: &str = "f_drw_words_overrun";

/// `usual`: the gap and the overrun of extension lines when nobody typed them.
pub(super) fn fields(w: &DrawingWords, usual: [f64; 2], out: &mut Vec<Field>) {
    let decimals = w.decimals.map_or(0, |d| usize::from(d) + 1);
    out.push(choice("f_drw_words_decimals", DECIMALS, decimals));
    out.push(flag("f_drw_words_zeros", w.keep_zeros));
    out.push(flag("f_drw_words_comma", w.comma));
    out.push(flag("f_drw_words_inches", w.inches.is_some()));
    if let Some(d) = w.inches {
        out.push(Field {
            key: "f_drw_words_inch_decimals",
            value: FieldValue::Integer {
                value: i64::from(d),
                min: 0,
                max: i64::from(MAX_DECIMALS),
            },
        });
    }
    let arrow = StoredArrow::ALL
        .iter()
        .position(|a| Some(*a) == w.arrow)
        .unwrap_or(0);
    out.push(choice("f_drw_words_arrow", StoredArrow::KEYS, arrow));
    for (key, v) in [
        (GAP, w.gap.unwrap_or(usual[0])),
        (OVERRUN, w.overrun.unwrap_or(usual[1])),
    ] {
        out.push(Field {
            key,
            value: FieldValue::Length(v),
        });
    }
}

/// Takes row `key`; false when it is none of these.
pub(super) fn set(w: &mut DrawingWords, key: &str, value: &FieldValue) -> bool {
    match (key, value) {
        ("f_drw_words_decimals", FieldValue::Choice { selected, .. }) => {
            let selected = (*selected).min(DECIMALS.len() - 1);
            w.decimals = selected.checked_sub(1).map(|d| d as u8)
        }
        ("f_drw_words_zeros", FieldValue::Bool(on)) => w.keep_zeros = *on,
        ("f_drw_words_comma", FieldValue::Bool(on)) => w.comma = *on,
        ("f_drw_words_inches", FieldValue::Bool(on)) => {
            w.inches = on.then(|| w.inches.unwrap_or(3))
        }
        ("f_drw_words_inch_decimals", FieldValue::Integer { value, .. }) => {
            w.inches = Some((*value).clamp(0, i64::from(MAX_DECIMALS)) as u8)
        }
        ("f_drw_words_arrow", FieldValue::Choice { selected, .. }) => {
            let all = StoredArrow::ALL;
            // The first is what is drawn without a word.
            w.arrow = Some(all[(*selected).min(all.len() - 1)]).filter(|a| *a != all[0])
        }
        (GAP, FieldValue::Length(v)) => w.gap = Some(*v),
        (OVERRUN, FieldValue::Length(v)) => w.overrun = Some(*v),
        _ => return false,
    }
    true
}
