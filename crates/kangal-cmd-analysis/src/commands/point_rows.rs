// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of what holds or loads faces from a point
//! (docs/design/analysis-options.md, "From a point"): the point, whose
//! directions count, and what is done with each of the six motions.

use super::analysis_values::{choice, lengths, put, row, POINT};
use crate::analysis::{Motion, PointAxes, PointHold, Restraint};
use crate::command::{Field, FieldValue};

/// Is it held from a point, and not at every place of its faces?
pub(super) const FROM_POINT: &str = "f_ana_from_point";
pub(super) const OWN_POINT: &str = "f_ana_own_point";
const AXES: &str = "f_ana_point_axes";
const TURNED: [&str; 3] = [
    "f_ana_point_about_x",
    "f_ana_point_about_y",
    "f_ana_point_about_z",
];
const LINK: &str = "f_ana_point_link";
const LINKS: &[&str] = &["ana_link_mean", "ana_link_stiff"];
const WITHIN: &str = "f_ana_point_within";
const DOES: [&str; 6] = [
    "f_ana_point_move_1",
    "f_ana_point_move_2",
    "f_ana_point_move_3",
    "f_ana_point_turn_1",
    "f_ana_point_turn_2",
    "f_ana_point_turn_3",
];
const BY: [&str; 6] = [
    "f_ana_point_move_1_by",
    "f_ana_point_move_2_by",
    "f_ana_point_move_3_by",
    "f_ana_point_turn_1_by",
    "f_ana_point_turn_2_by",
    "f_ana_point_turn_3_by",
];
const STIFF: [&str; 6] = [
    "f_ana_point_move_1_stiff",
    "f_ana_point_move_2_stiff",
    "f_ana_point_move_3_stiff",
    "f_ana_point_turn_1_stiff",
    "f_ana_point_turn_2_stiff",
    "f_ana_point_turn_3_stiff",
];

/// The switch between a face held at every place and one held from a point;
/// none for a restraint that knows no other way.
pub(super) fn switch(r: Restraint) -> Option<Field> {
    let on = match r {
        Restraint::Directions { .. } => false,
        Restraint::Point(_) => true,
        _ => return None,
    };
    Some(row(FROM_POINT, FieldValue::Bool(on)))
}

/// Whose directions count.
pub(super) fn axes_rows(axes: PointAxes, out: &mut Vec<Field>) {
    out.push(choice(AXES, PointAxes::KEYS, axes.index()));
    if let PointAxes::Turned(by) = axes {
        let all = TURNED.iter().zip(by);
        out.extend(all.map(|(key, v)| row(key, FieldValue::Angle(v))));
    }
}

pub(super) fn point_rows(at: Option<[f64; 3]>, out: &mut Vec<Field>) {
    out.push(row(OWN_POINT, FieldValue::Bool(at.is_some())));
    if let Some(at) = at {
        lengths(POINT, at, out);
    }
}

pub(super) fn rows(own: &PointHold, out: &mut Vec<Field>) {
    point_rows(own.at, out);
    axes_rows(own.axes, out);
    for (k, motion) in own.motions.iter().enumerate() {
        out.push(choice(DOES[k], Motion::KEYS, motion.index()));
        match *motion {
            Motion::Driven(by) if k < 3 => out.push(row(BY[k], FieldValue::Length(by))),
            Motion::Driven(by) => out.push(row(BY[k], FieldValue::Angle(by))),
            Motion::Elastic(stiff) => out.push(row(STIFF[k], FieldValue::Number(stiff))),
            Motion::Free | Motion::Held => {}
        }
    }
    out.push(choice(LINK, LINKS, usize::from(own.stiff)));
    let within = own.within.unwrap_or(0.0);
    out.push(row(WITHIN, FieldValue::Length(within)));
}

/// Takes a row of [`axes_rows`]; false: it is none of them.
pub(super) fn set_axes(axes: &mut PointAxes, key: &str, value: FieldValue) -> bool {
    match (key, value) {
        (AXES, FieldValue::Choice { selected, .. }) => {
            if selected != axes.index() {
                *axes = PointAxes::of_index(selected);
            }
        }
        (key, FieldValue::Angle(v)) if v.is_finite() => {
            let place = TURNED.iter().position(|k| *k == key);
            let (Some(i), PointAxes::Turned(by)) = (place, axes) else {
                return false;
            };
            by[i] = v;
        }
        _ => return false,
    }
    true
}

/// Takes a row of [`point_rows`]; false: it is none of them.
pub(super) fn set_point(at: &mut Option<[f64; 3]>, key: &str, value: FieldValue) -> bool {
    match (key, value, at) {
        (OWN_POINT, FieldValue::Bool(on), at) => {
            *at = on.then_some(at.unwrap_or_default());
            true
        }
        (key, value, Some(at)) => put(POINT, key, value, at),
        _ => false,
    }
}

pub(super) fn set(own: &mut PointHold, key: &str, value: FieldValue) {
    if set_point(&mut own.at, key, value) || set_axes(&mut own.axes, key, value) {
        return;
    }
    let place = |keys: &[&str]| keys.iter().position(|k| *k == key);
    match value {
        FieldValue::Choice { selected, .. } if key == LINK => own.stiff = selected == 1,
        FieldValue::Choice { selected, .. } => {
            if let Some(k) = place(&DOES).filter(|k| selected != own.motions[*k].index()) {
                own.motions[k] = Motion::of_index(selected);
            }
        }
        // 0 holds all of the faces.
        FieldValue::Length(v) if key == WITHIN && v >= 0.0 => {
            own.within = (v > 0.0).then_some(v);
        }
        FieldValue::Length(v) | FieldValue::Angle(v) if v.is_finite() => {
            if let Some(k) = place(&BY) {
                own.motions[k] = Motion::Driven(v);
            }
        }
        FieldValue::Number(v) if v.is_finite() && v >= 0.0 => {
            if let Some(k) = place(&STIFF) {
                own.motions[k] = Motion::Elastic(v);
            }
        }
        _ => {}
    }
}
