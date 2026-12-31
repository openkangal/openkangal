// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of the Blend dialog that shape how a side leaves its support
//! (docs/design/match-and-fill.md): the rate of the bend, the bulge and ends led
//! along the support's border.

use crate::command::{Field, FieldValue};
use crate::surface_ops::{BlendEnd, SurfaceContinuity};

const RATE: [&str; 2] = ["f_blend_rate1", "f_blend_rate2"];
const BULGE: [&str; 2] = ["f_blend_bulge1", "f_blend_bulge2"];
const START: [&str; 2] = ["f_blend_led_start1", "f_blend_led_start2"];
const END: [&str; 2] = ["f_blend_led_end1", "f_blend_led_end2"];

/// The rows of side `k` (0, 1): none where the side has nothing to leave.
pub(super) fn rows(k: usize, end: &BlendEnd) -> Vec<Field> {
    if end.support.is_none() || end.continuity == SurfaceContinuity::Point {
        return Vec::new();
    }
    let row = |key, value| Field { key, value };
    let mut out = Vec::new();
    if end.continuity == SurfaceContinuity::Curvature {
        out.push(row(RATE[k], FieldValue::Bool(end.rate)));
    }
    out.push(row(BULGE[k], FieldValue::Number(end.bulge)));
    out.push(row(START[k], FieldValue::Bool(end.led[0])));
    out.push(row(END[k], FieldValue::Bool(end.led[1])));
    out
}

/// Sets the row `key`; whether it is one of these. `end` gives the side.
pub(super) fn set<'a>(
    key: &str,
    value: &FieldValue,
    end: impl FnOnce(bool) -> &'a mut BlendEnd,
) -> bool {
    let all = [RATE, BULGE, START, END];
    let Some(which) = all.iter().position(|keys| keys.contains(&key)) else {
        return false;
    };
    let end = end(key.ends_with('2'));
    match (which, value) {
        (0, FieldValue::Bool(b)) => end.rate = *b,
        (1, FieldValue::Number(v)) => end.bulge = *v,
        (2, FieldValue::Bool(b)) => end.led[0] = *b,
        (3, FieldValue::Bool(b)) => end.led[1] = *b,
        _ => {}
    }
    true
}
