// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of a response case that stay as they are for most parts: how the
//! supports shake beside each other, how stiff motions add up in a shock,
//! damping at two frequencies, and the frequencies of a sweep. What a choice
//! asks for stands under it only while it is chosen.

use super::row;
use crate::analysis::{Looked, Running, Shaking, Stiff, StudyKind, SupportsGo, TwoDampings};
use crate::command::{Field, FieldValue};
use crate::i18n::{tr, Lang};
use crate::units::{NumberFormat, Quantity};

const BESIDE: &str = "f_ana_supports_beside";
const BESIDE_KEYS: &[&str] = &[
    "ana_beside_one",
    "ana_beside_apart",
    "ana_beside_wave",
    "ana_beside_worst",
];
const COMMON: &str = "f_ana_supports_common";
const ALONG: &str = "f_ana_wave_along";
const AXES: &[&str] = &["ana_wave_x", "ana_wave_y", "ana_wave_z"];
const SPEED: &str = "f_ana_wave_speed";
const LOSS: &str = "f_ana_wave_loss";
const SHEAR: &str = "f_ana_wave_shear";
const GROUND: &str = "f_ana_ground_moves";
const STIFF: &str = "f_ana_stiff_motions";
const TWO: &str = "f_ana_damping_two";
const TWO_FROM: &str = "f_ana_damping_at";
const TWO_TO: &str = "f_ana_damping_second_at";
const TWO_RATIO: &str = "f_ana_damping_second";
const LOOKED: &str = "f_ana_sweep_looked";
const LOOKED_KEYS: &[&str] = &["ana_looked_even", "ana_looked_octave"];
const COUNT: &str = "f_ana_sweep_count";
const RATE: &str = "f_ana_sweep_rate";
/// Where a sweep begins that cannot begin at rest, Hz.
const BEGINS: f64 = 1.0;

pub(super) fn quantity_of(key: &str) -> Option<Quantity> {
    match key {
        SPEED | SHEAR => Some(Quantity::Velocity),
        GROUND => Some(Quantity::Length),
        TWO_FROM | TWO_TO => Some(Quantity::Frequency),
        COMMON | LOSS | TWO_RATIO | RATE => Some(Quantity::Real),
        _ => None,
    }
}

fn beside_index(own: SupportsGo) -> usize {
    match own {
        SupportsGo::AsOne => 0,
        SupportsGo::Apart(_) => 1,
        SupportsGo::Wave(_) => 2,
        SupportsGo::Worst => 3,
    }
}

/// A random vibration has no largest values to be added up.
fn beside_keys(kind: StudyKind) -> &'static [&'static str] {
    match kind {
        StudyKind::Shock(_) => BESIDE_KEYS,
        _ => &BESIDE_KEYS[..3],
    }
}

/// How its supports shake beside each other.
pub(super) fn beside_rows(kind: StudyKind, own: Shaking, out: &mut Vec<Field>) {
    if !kind.can_shake_beside() {
        return;
    }
    let choice = |options, selected| FieldValue::Choice { options, selected };
    out.push(row(
        BESIDE,
        choice(beside_keys(kind), beside_index(own.beside)),
    ));
    match own.beside {
        SupportsGo::Apart(link) => out.push(row(COMMON, FieldValue::Number(link))),
        SupportsGo::Wave(w) => {
            out.push(row(ALONG, choice(AXES, w.along.into())));
            out.push(row(SPEED, FieldValue::Number(w.speed)));
            out.push(row(LOSS, FieldValue::Number(w.loss)));
            if w.loss > 0.0 {
                out.push(row(SHEAR, FieldValue::Number(w.shear)));
            }
        }
        SupportsGo::AsOne | SupportsGo::Worst => {}
    }
    if needs_ground(kind, own) {
        out.push(row(GROUND, FieldValue::Number(own.ground)));
    }
}

fn needs_ground(kind: StudyKind, own: Shaking) -> bool {
    matches!(kind, StudyKind::Shock(_)) && own.is_beside()
}

/// In a shock whose supports shake as one.
pub(super) fn stiff_rows(kind: StudyKind, own: Shaking, out: &mut Vec<Field>) {
    if matches!(kind, StudyKind::Shock(_)) && !own.is_beside() {
        let selected = Stiff::ALL.iter().position(|s| *s == own.stiff);
        out.push(row(
            STIFF,
            FieldValue::Choice {
                options: Stiff::KEYS,
                selected: selected.unwrap_or(0),
            },
        ));
    }
}

/// Under the typed damping.
pub(super) fn damping_rows(own: Shaking, out: &mut Vec<Field>) {
    if own.by_material {
        return;
    }
    out.push(row(TWO, FieldValue::Bool(own.second.is_some())));
    if let Some(s) = own.second {
        out.push(row(TWO_FROM, FieldValue::Number(s.from)));
        out.push(row(TWO_TO, FieldValue::Number(s.to)));
        out.push(row(TWO_RATIO, FieldValue::Number(100.0 * s.ratio)));
    }
}

/// Under the range of a sweep.
pub(super) fn sweep_rows(kind: StudyKind, out: &mut Vec<Field>) {
    let StudyKind::Harmonic(s) = kind else {
        return;
    };
    let choice = FieldValue::Choice {
        options: LOOKED_KEYS,
        selected: usize::from(matches!(s.looked, Looked::PerOctave(_))),
    };
    out.push(row(LOOKED, choice));
    let count = FieldValue::Integer {
        value: s.looked.count().into(),
        min: 1,
        max: Looked::MOST.into(),
    };
    out.push(row(COUNT, count));
    out.push(row(RATE, FieldValue::Number(s.rate)));
}

/// Puts `value` of row `key` into `kind`; false when the row is another's.
pub(super) fn set(kind: &mut StudyKind, key: &str, value: &FieldValue) -> bool {
    if let StudyKind::Harmonic(s) = kind {
        match (key, value) {
            (LOOKED, FieldValue::Choice { selected, .. }) => {
                s.looked = match selected {
                    1 => Looked::PerOctave(100),
                    _ => Looked::default(),
                };
            }
            (COUNT, FieldValue::Integer { value, .. }) => {
                let n = (*value).clamp(1, Looked::MOST.into()) as u32;
                s.looked = match s.looked {
                    Looked::Even(_) => Looked::Even(n),
                    Looked::PerOctave(_) => Looked::PerOctave(n),
                };
            }
            (RATE, FieldValue::Number(v)) if *v >= 0.0 && v.is_finite() => s.rate = *v,
            (LOOKED | COUNT | RATE, _) => {}
            _ => return in_shaking(&mut s.shaking, key, value),
        }
        let from_above = s.rate > 0.0 || matches!(s.looked, Looked::PerOctave(_));
        if from_above && s.from == 0.0 {
            s.from = BEGINS.min(0.5 * s.to);
        }
        return true;
    }
    (kind.shaking_mut()).is_some_and(|own| in_shaking(own, key, value))
}

fn in_shaking(own: &mut Shaking, key: &str, value: &FieldValue) -> bool {
    let before = *own;
    match (key, value) {
        (BESIDE, FieldValue::Choice { selected, .. }) => {
            if *selected != beside_index(own.beside) {
                own.beside = match selected {
                    0 => SupportsGo::AsOne,
                    1 => SupportsGo::Apart(0.0),
                    2 => SupportsGo::Wave(Running::USUAL),
                    _ => SupportsGo::Worst,
                };
            }
        }
        (COMMON, FieldValue::Number(v)) if (0.0..=1.0).contains(v) => {
            own.beside = SupportsGo::Apart(*v);
        }
        (GROUND, FieldValue::Number(v)) if *v >= 0.0 && v.is_finite() => own.ground = *v,
        (STIFF, FieldValue::Choice { selected, .. }) => {
            own.stiff = Stiff::ALL.get(*selected).copied().unwrap_or(own.stiff);
        }
        (TWO, FieldValue::Bool(on)) => own.second = on.then_some(TwoDampings::USUAL),
        (ALONG | SPEED | LOSS | SHEAR, _) => {
            if let SupportsGo::Wave(w) = &mut own.beside {
                in_wave(w, key, value);
            }
        }
        (TWO_FROM | TWO_TO | TWO_RATIO, FieldValue::Number(v)) => {
            if let Some(s) = &mut own.second {
                match key {
                    TWO_FROM => s.from = *v,
                    TWO_TO => s.to = *v,
                    _ => s.ratio = v / 100.0,
                }
            }
        }
        (COMMON | GROUND, _) => {}
        _ => return false,
    }
    // Two dampings that ask for a negative one are not taken.
    if own.second.is_some_and(|s| s.numbers(own.damping).is_none()) {
        own.second = before.second;
        if before.second.is_none() {
            own.second = Some(TwoDampings {
                ratio: own.damping,
                ..TwoDampings::USUAL
            });
        }
    }
    true
}

fn in_wave(w: &mut Running, key: &str, value: &FieldValue) {
    match (key, value) {
        (ALONG, FieldValue::Choice { selected, .. }) => w.along = (*selected).min(2) as u8,
        (SPEED, FieldValue::Number(v)) if *v != 0.0 && v.is_finite() => w.speed = *v,
        (LOSS, FieldValue::Number(v)) if (0.0..=10.0).contains(v) => w.loss = *v,
        (SHEAR, FieldValue::Number(v)) if *v > 0.0 && v.is_finite() => w.shear = *v,
        _ => {}
    }
}

/// What is not as usual, in words.
pub(super) fn said(
    kind: StudyKind,
    own: Shaking,
    f: &NumberFormat,
    lang: Lang,
) -> Vec<(&'static str, String)> {
    let mut rows = Vec::new();
    if let StudyKind::Harmonic(s) = kind {
        if s.looked != Looked::default() {
            sweep_rows(kind, &mut rows);
            rows.truncate(2);
        }
        if s.rate > 0.0 {
            rows.push(row(RATE, FieldValue::Number(s.rate)));
        }
    }
    if own.is_beside() {
        beside_rows(kind, own, &mut rows);
    }
    stiff_rows(kind, own, &mut rows);
    if own.second.is_some() {
        let first = rows.len();
        damping_rows(own, &mut rows);
        // Its numbers say that it is on.
        if rows.len() > first {
            rows.remove(first);
        }
    }
    let words = |r: Field| {
        let text = match r.value {
            FieldValue::Choice { options, selected } => {
                tr(lang, options.get(selected).copied().unwrap_or("")).to_owned()
            }
            FieldValue::Integer { value, .. } => value.to_string(),
            FieldValue::Number(v) => match quantity_of(r.key).unwrap_or(Quantity::Real) {
                Quantity::Real => f.result_number(Quantity::Real, v),
                other => f.result(other, v),
            },
            _ => String::new(),
        };
        (r.key, text)
    };
    rows.into_iter().map(words).collect()
}
