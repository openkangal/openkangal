// SPDX-License-Identifier: AGPL-3.0-or-later
//! The settings only one kind of study has, as rows of its dialog and as
//! lines of the report (docs/design/study-kinds.md).

use super::{blow, flow_rows, loading, notch_rows, repeating, rotor_rows, shaking};
use crate::analysis::{quantity_of_setting, OverTime, StudyKind};
use crate::analysis_sensors::ZERO_CELSIUS;
use crate::command::{Field, FieldValue};
use crate::forms;
use crate::i18n::Lang;
use crate::units::{NumberFormat, Quantity};

const MODES: &str = "f_ana_modes";
const FACTORS: &str = "f_ana_factors";
const END: &str = "f_ana_time_end";
const START: &str = "f_ana_time_start";
const ACCURACY: &str = "f_ana_time_accuracy";
const KEPT: &str = "f_ana_time_kept";
const SETTLES: &str = "f_ana_time_settles";
const SETTLED: &str = "f_ana_time_settled_within";
const UNTIL: &str = "f_ana_time_until";
const UNTIL_AT: &str = "f_ana_time_until_at";
const TURNED: &str = "f_ana_loads_turned";

/// A course ends when no more than this is to come, K, and at this
/// temperature, °C, when nothing else is said.
const USUAL_REST: f64 = 0.5;
const USUAL_LIMIT: f64 = 100.0;

/// What the number of row `key` measures.
pub(crate) fn quantity_of(key: &str) -> Option<Quantity> {
    match key {
        END => Some(Quantity::Time),
        START | UNTIL_AT => Some(Quantity::Temperature),
        ACCURACY | SETTLED => Some(Quantity::TemperatureDifference),
        repeating::SIZE | notch_rows::LENGTH => Some(Quantity::Length),
        key => blow::quantity_of(key)
            .or_else(|| shaking::quantity_of(key))
            .or_else(|| rotor_rows::quantity_of(key))
            .or_else(|| loading::quantity_of(key))
            .or_else(|| flow_rows::quantity_of(key))
            .or_else(|| quantity_of_setting(key)),
    }
}

fn over_time_rows(t: OverTime) -> Vec<Field> {
    let number = |key, value| Field {
        key,
        value: FieldValue::Number(value),
    };
    let switch = |key, on| Field {
        key,
        value: FieldValue::Bool(on),
    };
    let [min, max] = OverTime::KEPT.map(i64::from);
    let mut out = vec![
        number(END, t.end),
        number(START, t.start + ZERO_CELSIUS),
        number(ACCURACY, t.accuracy),
        Field {
            key: KEPT,
            value: FieldValue::Integer {
                value: t.kept.into(),
                min,
                max,
            },
        },
        switch(SETTLES, t.settles.is_some()),
    ];
    out.extend(t.settles.map(|k| number(SETTLED, k)));
    out.push(switch(UNTIL, t.until.is_some()));
    out.extend(t.until.map(|c| number(UNTIL_AT, c + ZERO_CELSIUS)));
    out
}

/// The rows of the settings of `kind`.
pub(crate) fn rows(kind: StudyKind) -> Vec<Field> {
    if let Some(own) = kind.shaking() {
        return shaking::rows(kind, own);
    }
    if let Some(own) = kind.blow() {
        return blow::rows(kind, own);
    }
    if kind.flowing().is_some() {
        return flow_rows::rows(kind);
    }
    match kind {
        StudyKind::Static | StudyKind::Combined | StudyKind::HeatSteady => Vec::new(),
        StudyKind::Form(f) => forms::rows(&f.settings),
        StudyKind::HeatOverTime(t) => over_time_rows(t),
        StudyKind::Rotor(s) => rotor_rows::rows(s),
        StudyKind::Nonlinear(l) => loading::rows(l),
        StudyKind::Fatigue(r) => repeating::rows(r),
        StudyKind::Frequency { modes } => vec![Field {
            key: MODES,
            value: FieldValue::Integer {
                value: modes as i64,
                min: 1,
                max: StudyKind::MOST_MODES as i64,
            },
        }],
        StudyKind::Buckling { factors, turned } => vec![
            Field {
                key: FACTORS,
                value: FieldValue::Integer {
                    value: factors as i64,
                    min: 1,
                    max: StudyKind::MOST_FACTORS as i64,
                },
            },
            Field {
                key: TURNED,
                value: FieldValue::Bool(turned),
            },
        ],
        // Shaken, hit or a flow: above.
        StudyKind::FlowThrough(_)
        | StudyKind::FlowAround(_)
        | StudyKind::Drop(_)
        | StudyKind::Impact(_)
        | StudyKind::Harmonic(_)
        | StudyKind::Random(_)
        | StudyKind::Shock(_)
        | StudyKind::MotionOverTime(_) => Vec::new(),
    }
}

/// Puts `value` of row `key` into `kind`.
pub(crate) fn set(kind: &mut StudyKind, key: &str, value: FieldValue) {
    let within = |value: i64, most: usize| value.clamp(1, most as i64) as usize;
    match (kind, key, value) {
        (StudyKind::Frequency { modes }, MODES, FieldValue::Integer { value, .. }) => {
            *modes = within(value, StudyKind::MOST_MODES);
        }
        (StudyKind::Buckling { factors, .. }, FACTORS, FieldValue::Integer { value, .. }) => {
            *factors = within(value, StudyKind::MOST_FACTORS);
        }
        (StudyKind::HeatOverTime(t), KEPT, FieldValue::Integer { value, .. }) => {
            let [least, most] = OverTime::KEPT.map(i64::from);
            t.kept = value.clamp(least, most) as u32;
        }
        (StudyKind::HeatOverTime(t), key, FieldValue::Number(v)) if v.is_finite() && v > 0.0 => {
            match key {
                END => t.end = v,
                START => t.start = v - ZERO_CELSIUS,
                ACCURACY => t.accuracy = v,
                SETTLED => t.settles = Some(v),
                UNTIL_AT => t.until = Some(v - ZERO_CELSIUS),
                _ => {}
            }
        }
        (StudyKind::HeatOverTime(t), SETTLES, FieldValue::Bool(on)) => {
            t.settles = on.then_some(USUAL_REST);
        }
        (StudyKind::HeatOverTime(t), UNTIL, FieldValue::Bool(on)) => {
            t.until = on.then_some(USUAL_LIMIT);
        }
        (StudyKind::Form(f), key, value) => forms::set(&mut f.settings, key, value),
        (StudyKind::Fatigue(r), key, value) => repeating::set(r, key, value),
        (StudyKind::Nonlinear(l), key, value) => loading::set(l, key, value),
        (StudyKind::Rotor(s), key, value) => rotor_rows::set(s, key, value),
        (StudyKind::Buckling { turned, .. }, TURNED, FieldValue::Bool(on)) => *turned = on,
        (kind, key, value) if kind.blow().is_some() => blow::set(kind, key, value),
        (kind, key, value) if kind.flowing().is_some() => flow_rows::set(kind, key, value),
        (kind, key, value) => shaking::set(kind, key, value),
    }
}

/// The settings of `kind` in words: the text key of each, and its value.
pub(crate) fn said(kind: StudyKind, f: &NumberFormat, lang: Lang) -> Vec<(&'static str, String)> {
    if let Some(own) = kind.shaking() {
        return shaking::said(kind, own, f, lang);
    }
    if let Some(own) = kind.blow() {
        return blow::said(kind, own, f, lang);
    }
    if kind.flowing().is_some() {
        return flow_rows::said(kind, f, lang);
    }
    match kind {
        StudyKind::Static | StudyKind::Combined | StudyKind::HeatSteady => Vec::new(),
        StudyKind::Form(own) => forms::said(&own.settings, f, lang),
        StudyKind::Fatigue(r) => repeating::said(r, f, lang),
        StudyKind::Nonlinear(l) => loading::said(l, f, lang),
        StudyKind::Rotor(s) => rotor_rows::said(s, f, lang),
        StudyKind::HeatOverTime(t) => [
            Some((END, f.result(Quantity::Time, t.end))),
            Some((
                START,
                f.result(Quantity::Temperature, t.start + ZERO_CELSIUS),
            )),
            Some((
                ACCURACY,
                f.result(Quantity::TemperatureDifference, t.accuracy),
            )),
            (t.settles).map(|k| (SETTLED, f.result(Quantity::TemperatureDifference, k))),
            (t.until).map(|c| (UNTIL_AT, f.result(Quantity::Temperature, c + ZERO_CELSIUS))),
        ]
        .into_iter()
        .flatten()
        .collect(),
        StudyKind::Frequency { modes } => vec![(MODES, modes.to_string())],
        StudyKind::Buckling { factors, .. } => vec![(FACTORS, factors.to_string())],
        StudyKind::FlowThrough(_)
        | StudyKind::FlowAround(_)
        | StudyKind::Drop(_)
        | StudyKind::Impact(_)
        | StudyKind::Harmonic(_)
        | StudyKind::Random(_)
        | StudyKind::Shock(_)
        | StudyKind::MotionOverTime(_) => Vec::new(),
    }
}
