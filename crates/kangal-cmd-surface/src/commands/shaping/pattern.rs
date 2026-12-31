// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of Surface Pattern (docs/design/surface-options.md §9a).

use super::slots::{slot, Slot};
use super::Want;
use crate::command::{Field, FieldValue};
use crate::i18n::{tr, Lang};
use crate::shaping::{PatternBy, SurfacePattern};

pub(super) const LEFT_OUT: &str = "f_srf_pattern_left_out";

const KINDS: &[&str] = &[
    "opt_srf_pattern_rows",
    "opt_srf_pattern_round",
    "opt_srf_pattern_points",
    "opt_srf_pattern_curve",
];

const ROWS: &[Slot] = &[
    slot("f_srf_pattern_element", Want::Element, false),
    slot("f_srf_pattern_direction", Want::Direction, false),
    slot("f_srf_pattern_direction2", Want::Direction, true),
];
const ROUND: &[Slot] = &[
    slot("f_srf_pattern_element", Want::Element, false),
    slot("f_srf_pattern_axis", Want::Axis, false),
];
const POINTS: &[Slot] = &[
    slot("f_srf_pattern_element", Want::Element, false),
    slot("f_srf_pattern_points", Want::Points, false),
    slot("f_srf_pattern_anchor", Want::Point, true),
];
const CURVE: &[Slot] = &[
    slot("f_srf_pattern_element", Want::Element, false),
    slot("f_srf_pattern_curve", Want::Curve, false),
];

pub(super) fn slots(x: &SurfacePattern) -> &'static [Slot] {
    match x.by {
        Some(PatternBy::Points) => POINTS,
        Some(PatternBy::Curve) => CURVE,
        None if x.round => ROUND,
        None => ROWS,
    }
}

/// The row above the boxes.
pub(super) fn kind_row(x: &SurfacePattern) -> Field {
    let selected = match x.by {
        Some(PatternBy::Points) => 2,
        Some(PatternBy::Curve) => 3,
        None => usize::from(x.round),
    };
    Field {
        key: "f_srf_pattern_kind",
        value: FieldValue::Choice {
            options: KINDS,
            selected,
        },
    }
}

/// The rows after the boxes.
pub(super) fn values(x: &SurfacePattern) -> Vec<Field> {
    let row = |key, value| Field { key, value };
    let count = |n: u32| FieldValue::Integer {
        value: i64::from(n),
        min: 1,
        max: 500,
    };
    let mut rows = Vec::new();
    if x.by != Some(PatternBy::Points) {
        rows.push(row("f_srf_pattern_count", count(x.count)));
        let (whole, angle, spacing) = match x.by {
            Some(_) => ("f_srf_pattern_whole_curve", false, !x.whole_turn),
            None if x.round => ("f_srf_pattern_whole", !x.whole_turn, false),
            None => ("", false, true),
        };
        if !whole.is_empty() {
            rows.push(row(whole, FieldValue::Bool(x.whole_turn)));
        }
        if angle {
            rows.push(row("f_srf_pattern_angle", FieldValue::Angle(x.angle)));
        }
        if spacing {
            rows.push(row("f_srf_pattern_spacing", FieldValue::Length(x.spacing)));
        }
        rows.push(row("f_srf_pattern_reverse", FieldValue::Bool(x.reversed)));
    }
    if x.by == Some(PatternBy::Curve) {
        rows.push(row("f_srf_pattern_turning", FieldValue::Bool(x.turning)));
    }
    if x.by.is_none() && !x.round && x.direction2.is_some() {
        rows.push(row("f_srf_pattern_count2", count(x.count2)));
        rows.push(row(
            "f_srf_pattern_spacing2",
            FieldValue::Length(x.spacing2),
        ));
        rows.push(row(
            "f_srf_pattern_staggered",
            FieldValue::Bool(x.staggered),
        ));
    }
    rows.push(row(LEFT_OUT, FieldValue::Text));
    rows
}

pub(super) fn set(x: &mut SurfacePattern, key: &str, value: FieldValue) {
    match (key, value) {
        ("f_srf_pattern_kind", FieldValue::Choice { selected, .. }) => {
            let by = match selected {
                2 => Some(PatternBy::Points),
                3 => Some(PatternBy::Curve),
                _ => None,
            };
            let round = selected == 1;
            // A direction is no axis and an axis no direction of a row that
            // would be meant; a number names another copy in another way.
            if by.is_none() && round != x.round {
                x.direction = None;
            }
            if (by, round) != (x.by, x.round) {
                x.left_out.clear();
            }
            x.by = by;
            if by.is_none() {
                x.round = round;
            }
        }
        ("f_srf_pattern_count", FieldValue::Integer { value, .. }) => {
            x.count = value.clamp(1, 500) as u32;
        }
        ("f_srf_pattern_count2", FieldValue::Integer { value, .. }) => {
            x.count2 = value.clamp(1, 500) as u32;
        }
        ("f_srf_pattern_spacing", FieldValue::Length(v)) => x.spacing = v,
        ("f_srf_pattern_spacing2", FieldValue::Length(v)) => x.spacing2 = v,
        ("f_srf_pattern_angle", FieldValue::Angle(v)) => x.angle = v,
        ("f_srf_pattern_whole" | "f_srf_pattern_whole_curve", FieldValue::Bool(v)) => {
            x.whole_turn = v;
        }
        ("f_srf_pattern_reverse", FieldValue::Bool(v)) => x.reversed = v,
        ("f_srf_pattern_staggered", FieldValue::Bool(v)) => x.staggered = v,
        ("f_srf_pattern_turning", FieldValue::Bool(v)) => x.turning = v,
        _ => {}
    }
}

/// The text of the row of the copies left out.
pub(super) fn left_out_text(x: &SurfacePattern, lang: Lang) -> String {
    if x.left_out.is_empty() {
        return tr(lang, "srf_pattern_click_one").to_owned();
    }
    let numbers: Vec<String> = x.left_out.iter().map(u32::to_string).collect();
    numbers.join(", ")
}
