// SPDX-License-Identifier: AGPL-3.0-or-later
//! The settings of a rotor case as rows of its dialog and as lines of the
//! report (docs/design/study-kinds.md, "Rotors").

use crate::analysis::{Speeds, StiffnessRange};
use crate::command::{Field, FieldValue};
use crate::i18n::{tr, Lang};
use crate::units::{NumberFormat, Quantity};

const MOST: &str = "f_ana_most_speed";
const RUNNING: &str = "f_ana_running_speed";
const MOTIONS: &str = "f_ana_motions";
const ALSO: &str = "f_ana_also_driven";
const RUNNING_TO: &str = "f_ana_running_to";
const APART: &str = "f_ana_critical_apart";
const HARMLESS: &str = "f_ana_critical_harmless";
const MAP: &str = "f_ana_bearing_map";
const MAP_LEAST: &str = "f_ana_bearing_map_least";
const MAP_MOST: &str = "f_ana_bearing_map_most";
const WAY: &str = "f_ana_rotor_way";
/// What the shaft does, in the order of `Speeds::twisting`.
const WAYS: &[&str] = &["ana_rotor_bends", "ana_rotor_twists"];

pub(super) fn quantity_of(key: &str) -> Option<Quantity> {
    matches!(key, MOST | RUNNING | RUNNING_TO).then_some(Quantity::AngularVelocity)
}

pub(super) fn rows(s: Speeds) -> Vec<Field> {
    let number = |key, value| Field {
        key,
        value: FieldValue::Number(value),
    };
    let mut out = vec![
        Field {
            key: WAY,
            value: FieldValue::Choice {
                options: WAYS,
                selected: usize::from(s.twisting),
            },
        },
        number(MOST, s.most),
        number(RUNNING, s.running),
    ];
    // Only what runs somewhere can be near to it.
    if s.running > 0.0 {
        out.push(number(RUNNING_TO, s.running_to));
        out.push(number(APART, 100.0 * s.apart));
        if s.apart > 0.0 {
            out.push(number(HARMLESS, s.harmless));
        }
    }
    out.extend([
        Field {
            key: MOTIONS,
            value: FieldValue::Integer {
                value: s.motions.into(),
                min: 1,
                max: Speeds::MOST_MOTIONS.into(),
            },
        },
        number(ALSO, s.also),
    ]);
    // The bearings do not hold the twisting.
    if !s.twisting {
        out.push(Field {
            key: MAP,
            value: FieldValue::Bool(s.map.is_some()),
        });
        if let Some(range) = s.map {
            out.push(number(MAP_LEAST, range.least));
            out.push(number(MAP_MOST, range.most));
        }
    }
    out
}

/// Puts `value` of row `key` into `s`.
pub(super) fn set(s: &mut Speeds, key: &str, value: FieldValue) {
    match (key, value) {
        (WAY, FieldValue::Choice { selected, .. }) => s.twisting = selected == 1,
        (MOTIONS, FieldValue::Integer { value, .. }) => {
            s.motions = value.clamp(1, Speeds::MOST_MOTIONS.into()) as u32;
        }
        (MAP, FieldValue::Bool(on)) => {
            s.map = on.then_some(s.map.unwrap_or(StiffnessRange::USUAL));
        }
        (MAP_LEAST | MAP_MOST, FieldValue::Number(v)) => {
            if let Some(range) = s.map.as_mut().filter(|_| v.is_finite() && v > 0.0) {
                match key {
                    MAP_LEAST => range.least = v,
                    _ => range.most = v,
                }
            }
        }
        (MOST, FieldValue::Number(v)) if v.is_finite() && v > 0.0 => s.most = v,
        (key, FieldValue::Number(v)) if v.is_finite() && v >= 0.0 => match key {
            RUNNING => s.running = v,
            ALSO => s.also = v,
            RUNNING_TO => s.running_to = v,
            APART => s.apart = 0.01 * v,
            HARMLESS => s.harmless = v,
            _ => {}
        },
        _ => {}
    }
}

/// The settings in words: the text key of each, and its value.
pub(super) fn said(s: Speeds, f: &NumberFormat, lang: Lang) -> Vec<(&'static str, String)> {
    let speed = |v| f.result(Quantity::AngularVelocity, v);
    let number = |v| f.result_number(Quantity::Real, v);
    let way = tr(lang, WAYS[usize::from(s.twisting)]).to_owned();
    let mut out = vec![(WAY, way), (MOST, speed(s.most))];
    let mut more = |key, v, text: &dyn Fn(f64) -> String| {
        if v > 0.0 {
            out.push((key, text(v)));
        }
    };
    more(RUNNING, s.running, &speed);
    let percent = |v: f64| number(100.0 * v);
    if s.running > 0.0 {
        more(RUNNING_TO, s.running_to, &speed);
        more(APART, s.apart, &percent);
        if s.apart > 0.0 {
            more(HARMLESS, s.harmless, &number);
        }
    }
    more(ALSO, s.also, &number);
    if let Some(range) = s.map.filter(|_| !s.twisting) {
        more(MAP_LEAST, range.least, &number);
        more(MAP_MOST, range.most, &number);
    }
    out
}
