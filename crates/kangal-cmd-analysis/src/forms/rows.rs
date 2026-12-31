// SPDX-License-Identifier: AGPL-3.0-or-later
//! The settings of a form as rows of a dialog and as words.

use super::offered;
use crate::analysis::{Setting, Settings, Takes};
use crate::command::{Field, FieldValue};
use crate::i18n::{tr, Lang};
use crate::units::{NumberFormat, Quantity};

fn value_of(s: &Setting, v: f64) -> FieldValue {
    match s.takes {
        Takes::Number {
            quantity: Quantity::Length,
            ..
        } => FieldValue::Length(v),
        Takes::Number { .. } => FieldValue::Number(v),
        Takes::Count { least, most, .. } => FieldValue::Integer {
            value: v as i64,
            min: least.into(),
            max: most.into(),
        },
        Takes::Switch(_) => FieldValue::Bool(v != 0.0),
        Takes::Choice { ids, keys, .. } => {
            let (options, selected) = offered::shown(s.key, ids, keys, v as usize);
            FieldValue::Choice { options, selected }
        }
        // Its row is made with the table (commands/shaking).
        Takes::Table { .. } => FieldValue::Edit,
    }
}

/// The settings asked for but the table, which is the study's.
fn asked(settings: &Settings) -> impl Iterator<Item = (&'static Setting, f64)> + '_ {
    let all = settings.asked();
    all.filter(|(s, _)| !matches!(s.takes, Takes::Table { .. }))
}

/// What is asked for with the settings as they are.
pub(crate) fn rows(settings: &Settings) -> Vec<Field> {
    let row = |(s, v): (&'static Setting, f64)| Field {
        key: s.key,
        value: value_of(s, v),
    };
    asked(settings).map(row).collect()
}

/// The user set row `key`; a value that cannot be is not taken.
pub(crate) fn set(settings: &mut Settings, key: &str, value: FieldValue) {
    let v = match value {
        // An angle is shown as a number held in radians; one given as an angle is the same
        // value and must not be dropped without a word.
        FieldValue::Number(v) | FieldValue::Length(v) | FieldValue::Angle(v) => v,
        FieldValue::Integer { value, .. } => value as f64,
        FieldValue::Bool(on) => f64::from(u8::from(on)),
        FieldValue::Choice { options, selected } => {
            let of = settings.asked().find(|(s, _)| s.key == key);
            match of.map(|(s, _)| s.takes) {
                Some(Takes::Choice { ids, keys, .. }) => {
                    offered::chosen(key, ids, keys, options, selected) as f64
                }
                _ => return,
            }
        }
        _ => return,
    };
    settings.put(key, v);
}

/// What is asked for in words: the text key of each and its value.
pub(crate) fn said(
    settings: &Settings,
    f: &NumberFormat,
    lang: Lang,
) -> Vec<(&'static str, String)> {
    let word = |(s, v): (&'static Setting, f64)| {
        let value = match s.takes {
            Takes::Number { quantity, .. } => f.result(quantity, v),
            Takes::Count { .. } => format!("{v}"),
            Takes::Switch(_) => tr(lang, if v != 0.0 { "ana_yes" } else { "ana_no" }).to_owned(),
            Takes::Choice { keys, .. } => tr(lang, keys[v as usize]).to_owned(),
            Takes::Table { .. } => String::new(),
        };
        (s.key, value)
    };
    asked(settings).map(word).collect()
}

/// The same in one line.
pub(crate) fn in_words(settings: &Settings, f: &NumberFormat, lang: Lang) -> String {
    let all = said(settings, f, lang).into_iter();
    let each: Vec<String> = all
        .map(|(key, value)| format!("{}: {value}", tr(lang, key)))
        .collect();
    each.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{Filled, LIGHT_IN};

    #[test]
    fn an_angle_is_taken_as_an_angle_and_as_a_number() {
        let key = "f_ana_light_field";
        for given in [FieldValue::Angle(0.3), FieldValue::Number(0.3)] {
            let mut own = Filled::usual(&LIGHT_IN).settings;
            set(&mut own, key, given);
            assert_eq!(own.get("field"), 0.3, "{given:?}");
        }
    }
}
