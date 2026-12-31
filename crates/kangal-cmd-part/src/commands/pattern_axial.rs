// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of a circular pattern along its axis in its dialog, and the open
//! area of a pattern of one hole (docs/design/part-options.md §4).

use crate::command::{Cx, Field, FieldValue};
use crate::doc::{AngularMode, CircPattern, FeatureKind, MAX_INSTANCES};
use std::f64::consts::PI;

const HEAD: &str = "f_cp_axial";
const ROWS: &str = "f_cp_axial_rows";
const SPACING: &str = "f_cp_axial_spacing";
const OUTWARD: &str = "f_cp_axial_outward";
const STAGGERED: &str = "f_cp_axial_staggered";
const OPEN: &str = "f_cp_open_area";

/// The area of the hole the pattern repeats, mm²; `None`: something else.
pub fn hole_area(cx: &Cx, p: &CircPattern) -> Option<f64> {
    let [object] = p.objects[..] else {
        return None;
    };
    match &cx.doc.feature(object)?.kind {
        FeatureKind::Hole(h) => Some(PI / 4.0 * h.diameter * h.diameter),
        _ => None,
    }
}

/// How many instances share an angular place: circles times rows.
fn sharing(p: &CircPattern) -> Option<f64> {
    let circles = p.crown.layout().ok()?.0;
    Some(f64::from(circles) * f64::from(p.axial.layout().ok()?))
}

/// The rows of the dialog; `hole`: the area of the hole repeated.
pub fn rows(p: &CircPattern, hole: Option<f64>) -> Vec<Field> {
    let x = &p.axial;
    let count = FieldValue::Integer {
        value: i64::from(x.rows),
        min: 1,
        max: i64::from(MAX_INSTANCES),
    };
    let mut all = vec![(HEAD, FieldValue::Heading), (ROWS, count)];
    if x.rows > 1 {
        all.extend([
            (SPACING, FieldValue::Length(x.spacing)),
            (OUTWARD, FieldValue::Length(x.outward)),
            (STAGGERED, FieldValue::Bool(x.staggered)),
        ]);
    }
    let made = p
        .count()
        .map_or(0, |n| n.saturating_sub(p.skipped.len() as u32));
    all.extend(hole.map(|a| (OPEN, FieldValue::Number(a * f64::from(made)))));
    let field = |(key, value)| Field { key, value };
    all.into_iter().map(field).collect()
}

/// Takes a row's new value; `false` when `key` is another row. An open area
/// gives the number of holes round the axis, evenly spread, that reaches it.
pub fn set(p: &mut CircPattern, hole: Option<f64>, key: &str, value: &FieldValue) -> bool {
    match (key, value) {
        (ROWS, FieldValue::Integer { value, .. }) => {
            p.axial.rows = (*value).clamp(1, i64::from(MAX_INSTANCES)) as u32;
        }
        (SPACING, FieldValue::Length(v)) => p.axial.spacing = *v,
        (OUTWARD, FieldValue::Length(v)) => p.axial.outward = *v,
        (STAGGERED, FieldValue::Bool(on)) => p.axial.staggered = *on,
        (OPEN, FieldValue::Number(wanted)) => {
            if let (Some(area), Some(sharing)) = (hole, sharing(p)) {
                let round = (wanted / (area * sharing) - 1e-9).ceil();
                p.mode = AngularMode::CompleteCrown;
                p.instances = round.clamp(1.0, f64::from(MAX_INSTANCES)) as u32;
            }
        }
        _ => return false,
    }
    true
}
