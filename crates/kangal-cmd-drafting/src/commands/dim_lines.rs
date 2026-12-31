// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows for the lines of one dimension (docs/design/shop-notes.md):
//! slanted or missing extension lines, the text beside, the line of a radius.
//! Dimension Properties shows them under More.

use super::dim_rows::{choice, flag, DimShape};
use crate::command::{Field, FieldValue};
use crate::drawing_dim_look::{DimLook, StoredRadius, SLANTS, USUAL_SLANT};

const EXTENSION: &[&str] = &[
    "drw_extension_both",
    "drw_extension_second",
    "drw_extension_first",
    "drw_extension_none",
];

pub(super) fn fields(l: &DimLook, shape: DimShape, out: &mut Vec<Field>) {
    if shape.straight {
        out.push(flag("f_drw_dim_slanted", l.slant.is_some()));
        if let Some(a) = l.slant {
            out.push(Field {
                key: "f_drw_dim_slant",
                value: FieldValue::Angle(a.to_radians()),
            });
        }
        let missing = usize::from(l.no_extension[0]) + 2 * usize::from(l.no_extension[1]);
        out.push(choice("f_drw_dim_extension", EXTENSION, missing));
        out.push(flag("f_drw_dim_beside", l.beside));
    }
    if shape.radius {
        let at = StoredRadius::ALL.iter().position(|r| *r == l.radius);
        let at = at.unwrap_or(0);
        out.push(choice("f_drw_dim_radius_line", StoredRadius::KEYS, at));
    }
}

/// Takes row `key`; false when it is none of these.
pub(super) fn set(l: &mut DimLook, key: &str, value: &FieldValue) -> bool {
    match (key, value) {
        ("f_drw_dim_slanted", FieldValue::Bool(on)) => {
            l.slant = on.then(|| l.slant.unwrap_or(USUAL_SLANT))
        }
        ("f_drw_dim_slant", FieldValue::Angle(a)) => {
            l.slant = Some(a.to_degrees().clamp(SLANTS[0], SLANTS[1]))
        }
        ("f_drw_dim_extension", FieldValue::Choice { selected, .. }) => {
            l.no_extension = [selected & 1 != 0, selected & 2 != 0]
        }
        ("f_drw_dim_beside", FieldValue::Bool(on)) => l.beside = *on,
        ("f_drw_dim_radius_line", FieldValue::Choice { selected, .. }) => {
            l.radius = StoredRadius::ALL[(*selected).min(3)]
        }
        ("f_drw_dim_one_unit", FieldValue::Bool(on)) => l.one_unit = *on,
        _ => return false,
    }
    true
}
