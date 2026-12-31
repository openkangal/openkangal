// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of a shaft bearing in its dialog
//! (docs/design/study-kinds.md, "Rotors").

use crate::analysis::{BearingAt, DownAxis, Restraint, Uneven};
use crate::command::{Field, FieldValue};

const STIFFNESS: &str = "f_ana_bearing_stiffness";
pub(super) const DAMPING: &str = "f_ana_bearing_damping";
const CHANGES: &str = "f_ana_bearing_changes";
pub(super) const SPEED: &str = "f_ana_bearing_speed";
const FAST_STIFFNESS: &str = "f_ana_bearing_fast_stiffness";
const FAST_DAMPING: &str = "f_ana_bearing_fast_damping";
const UNEVEN: &str = "f_ana_bearing_uneven";
const DOWN: &str = "f_ana_bearing_down";
const DOWN_STIFFNESS: &str = "f_ana_bearing_down_stiffness";
const DOWN_DAMPING: &str = "f_ana_bearing_down_damping";
/// The force down for a way across, then the force across for a way down.
const COUPLED: [&str; 2] = [
    "f_ana_bearing_down_by_across",
    "f_ana_bearing_across_by_down",
];
const COUPLED_DAMPING: [&str; 2] = [
    "f_ana_bearing_down_by_across_damping",
    "f_ana_bearing_across_by_down_damping",
];
/// 1/min, before the user says it.
const USUAL_SPEED: f64 = 10_000.0;

pub(super) fn rows(r: Restraint, out: &mut Vec<Field>) {
    let Restraint::ShaftBearing {
        stiffness,
        damping,
        faster,
        uneven,
    } = r
    else {
        return;
    };
    let mut row = |key, value| out.push(Field { key, value });
    row(STIFFNESS, FieldValue::Number(stiffness));
    row(DAMPING, FieldValue::Number(damping));
    row(CHANGES, FieldValue::Bool(faster.is_some()));
    if let Some(at) = faster {
        row(SPEED, FieldValue::Number(at.speed));
        row(FAST_STIFFNESS, FieldValue::Number(at.stiffness));
        row(FAST_DAMPING, FieldValue::Number(at.damping));
    }
    row(UNEVEN, FieldValue::Bool(uneven.is_some()));
    if let Some(u) = uneven {
        let options = DownAxis::KEYS;
        let selected = u.down as usize;
        row(DOWN, FieldValue::Choice { options, selected });
        row(DOWN_STIFFNESS, FieldValue::Number(u.stiffness));
        row(DOWN_DAMPING, FieldValue::Number(u.damping));
        for i in 0..2 {
            row(COUPLED[i], FieldValue::Number(u.coupled_stiffness[i]));
        }
        for i in 0..2 {
            row(COUPLED_DAMPING[i], FieldValue::Number(u.coupled_damping[i]));
        }
    }
}

pub(super) fn set(r: &mut Restraint, key: &str, value: FieldValue) {
    let Restraint::ShaftBearing {
        stiffness,
        damping,
        faster,
        uneven,
    } = r
    else {
        return;
    };
    if let Some(u) = uneven {
        if set_uneven(u, key, &value) {
            return;
        }
    }
    match (key, value, faster) {
        (CHANGES, FieldValue::Bool(on), faster) => {
            *faster = on.then_some(BearingAt {
                speed: USUAL_SPEED,
                stiffness: *stiffness,
                damping: *damping,
            });
            // One of both: other values at a speed or in a direction.
            if on {
                *uneven = None;
            }
        }
        (UNEVEN, FieldValue::Bool(on), faster) => {
            *uneven = on.then_some(Uneven {
                down: DownAxis::default(),
                stiffness: *stiffness,
                damping: *damping,
                coupled_stiffness: [0.0; 2],
                coupled_damping: [0.0; 2],
            });
            if on {
                *faster = None;
            }
        }
        (_, FieldValue::Number(v), _) if !v.is_finite() || v < 0.0 => {}
        (STIFFNESS, FieldValue::Number(v), _) => *stiffness = v,
        (DAMPING, FieldValue::Number(v), _) => *damping = v,
        (SPEED, FieldValue::Number(v), Some(at)) if v > 0.0 => at.speed = v,
        (FAST_STIFFNESS, FieldValue::Number(v), Some(at)) => at.stiffness = v,
        (FAST_DAMPING, FieldValue::Number(v), Some(at)) => at.damping = v,
        _ => {}
    }
}

/// False when `key` is no row of `u`.
fn set_uneven(u: &mut Uneven, key: &str, value: &FieldValue) -> bool {
    let place = |keys: [&str; 2]| keys.iter().position(|k| *k == key);
    match value {
        FieldValue::Choice { selected, .. } if key == DOWN => {
            u.down = DownAxis::ALL.get(*selected).copied().unwrap_or(u.down);
        }
        FieldValue::Number(v) => {
            let own = match (key, place(COUPLED), place(COUPLED_DAMPING)) {
                (_, Some(i), _) => &mut u.coupled_stiffness[i],
                (_, _, Some(i)) => &mut u.coupled_damping[i],
                (DOWN_STIFFNESS, ..) if *v >= 0.0 => &mut u.stiffness,
                (DOWN_DAMPING, ..) if *v >= 0.0 => &mut u.damping,
                _ => return matches!(key, DOWN_STIFFNESS | DOWN_DAMPING),
            };
            if v.is_finite() {
                *own = *v;
            }
        }
        _ => return false,
    }
    true
}
