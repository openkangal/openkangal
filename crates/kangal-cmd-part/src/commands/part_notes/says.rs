// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows for what a note says: one set for each kind.

use crate::command::{Field, FieldValue};
use crate::commands::hole_tolerance::HOLE_TOLERANCES;
use crate::drawing_dim::{
    characteristic_index, parse_datums, CHARACTERISTICS, CHARACTERISTIC_KEYS,
};
use crate::part_notes::{letters_missing, NoteKind, NoteTable};

const KIND: &str = "f_note_kind";
const TOLERANCE: &str = "f_note_tolerance";
const UPPER: &str = "f_note_upper";
const LOWER: &str = "f_note_lower";
const CLASS: &str = "f_note_class";
const CHARACTERISTIC: &str = "f_note_characteristic";
const VALUE: &str = "f_note_value";
const ROUND: &str = "f_note_round";
const MODIFIER: &str = "f_note_modifier";
const DATUMS: &str = "f_note_datums";
const LETTER: &str = "f_note_letter";
const ROUGHNESS: &str = "f_note_roughness";
pub const TEXT: &str = "f_note_text";

const KINDS: &[&str] = &[
    "note_kind_size",
    "note_kind_frame",
    "note_kind_datum",
    "note_kind_roughness",
    "note_kind_text",
];
const MODIFIERS: &[&str] = &[
    "note_modifier_none",
    "note_modifier_max",
    "note_modifier_least",
];
const LETTERS: [Option<&str>; 3] = [None, Some("M"), Some("L")];

const UNSAID: NoteKind = NoteKind::Size {
    upper: None,
    lower: None,
    class: String::new(),
};

pub fn first() -> NoteKind {
    UNSAID
}

pub fn is_size(kind: &NoteKind) -> bool {
    matches!(kind, NoteKind::Size { .. })
}

/// What a new note says after one that said `kind`: the same again, a datum
/// its next letter, a text nothing.
pub fn again(kind: &NoteKind, table: &NoteTable) -> NoteKind {
    match kind {
        NoteKind::Datum { .. } | NoteKind::Text { .. } => made(index(kind), table),
        kind => kind.clone(),
    }
}

fn index(kind: &NoteKind) -> usize {
    match kind {
        NoteKind::Size { .. } => 0,
        NoteKind::Frame { .. } => 1,
        NoteKind::Datum { .. } => 2,
        NoteKind::Roughness { .. } => 3,
        NoteKind::Text { .. } => 4,
    }
}

/// A new note of kind `index`. A frame starts with flatness, which needs no
/// datum.
fn made(index: usize, table: &NoteTable) -> NoteKind {
    match index {
        0 => UNSAID,
        1 => NoteKind::Frame {
            characteristic: "Flatness".into(),
            diameter_zone: false,
            value: "0.1".into(),
            modifier: None,
            datums: Vec::new(),
        },
        2 => NoteKind::Datum {
            letter: table.next_letter(),
        },
        3 => NoteKind::Roughness { value: 3.2 },
        _ => NoteKind::Text {
            text: String::new(),
        },
    }
}

fn choice(key: &'static str, options: &'static [&'static str], selected: usize) -> Field {
    let value = FieldValue::Choice { options, selected };
    Field { key, value }
}

fn edit(key: &'static str) -> Field {
    let value = FieldValue::Edit;
    Field { key, value }
}

pub fn kind_row(kind: &NoteKind) -> Field {
    choice(KIND, KINDS, index(kind))
}

pub fn rows(kind: &NoteKind) -> Vec<Field> {
    match kind {
        NoteKind::Size {
            upper,
            lower,
            class,
        } => {
            let length = |key, v: f64| Field {
                key,
                value: FieldValue::Length(v),
            };
            match (upper, lower) {
                (Some(u), Some(l)) => vec![
                    choice(TOLERANCE, HOLE_TOLERANCES, 1),
                    length(UPPER, *u),
                    length(LOWER, *l),
                ],
                _ if !class.is_empty() => {
                    vec![choice(TOLERANCE, HOLE_TOLERANCES, 2), edit(CLASS)]
                }
                _ => vec![choice(TOLERANCE, HOLE_TOLERANCES, 0)],
            }
        }
        NoteKind::Frame {
            characteristic,
            diameter_zone,
            modifier,
            ..
        } => {
            let of = characteristic_index(characteristic).unwrap_or(1);
            let m = LETTERS.iter().position(|l| *l == modifier.as_deref());
            vec![
                choice(CHARACTERISTIC, CHARACTERISTIC_KEYS, of),
                edit(VALUE),
                Field {
                    key: ROUND,
                    value: FieldValue::Bool(*diameter_zone),
                },
                choice(MODIFIER, MODIFIERS, m.unwrap_or(0)),
                edit(DATUMS),
            ]
        }
        NoteKind::Datum { .. } => vec![edit(LETTER)],
        NoteKind::Roughness { value } => vec![Field {
            key: ROUGHNESS,
            value: FieldValue::Number(*value),
        }],
        NoteKind::Text { .. } => vec![edit(TEXT)],
    }
}

pub fn set_field(kind: &mut NoteKind, key: &str, value: FieldValue, table: &NoteTable) {
    match (kind, key, value) {
        (kind, KIND, FieldValue::Choice { selected, .. }) => {
            if selected != index(kind) {
                *kind = made(selected, table);
            }
        }
        (kind @ NoteKind::Size { .. }, TOLERANCE, FieldValue::Choice { selected, .. }) => {
            *kind = match selected {
                1 => NoteKind::Size {
                    upper: Some(0.1),
                    lower: Some(-0.1),
                    class: String::new(),
                },
                2 => NoteKind::Size {
                    upper: None,
                    lower: None,
                    class: "H7".into(),
                },
                _ => UNSAID,
            };
        }
        (NoteKind::Size { upper, .. }, UPPER, FieldValue::Length(v)) => *upper = Some(v),
        (NoteKind::Size { lower, .. }, LOWER, FieldValue::Length(v)) => *lower = Some(v),
        (
            NoteKind::Frame { characteristic, .. },
            CHARACTERISTIC,
            FieldValue::Choice { selected, .. },
        ) => {
            if let Some((name, _)) = CHARACTERISTICS.get(selected) {
                *characteristic = (*name).to_owned();
            }
        }
        (NoteKind::Frame { diameter_zone, .. }, ROUND, FieldValue::Bool(on)) => {
            *diameter_zone = on;
        }
        (NoteKind::Frame { modifier, .. }, MODIFIER, FieldValue::Choice { selected, .. }) => {
            let letter = LETTERS.get(selected).copied().flatten();
            *modifier = letter.map(str::to_owned);
        }
        (NoteKind::Roughness { value }, ROUGHNESS, FieldValue::Number(v)) => *value = v,
        _ => {}
    }
}

pub fn text(kind: &NoteKind, key: &str) -> String {
    match (kind, key) {
        (NoteKind::Size { class, .. }, CLASS) => class.clone(),
        (NoteKind::Frame { value, .. }, VALUE) => value.clone(),
        (NoteKind::Frame { datums, .. }, DATUMS) => datums.join(" "),
        (NoteKind::Datum { letter }, LETTER) => letter.clone(),
        (NoteKind::Text { text }, TEXT) => text.clone(),
        _ => String::new(),
    }
}

pub fn set_text(kind: &mut NoteKind, key: &str, typed: &str) -> Result<(), &'static str> {
    match (kind, key) {
        (NoteKind::Size { class, .. }, CLASS) => {
            let typed = typed.trim();
            // An empty class would be no tolerance: that has a choice.
            if typed.is_empty() {
                return Err("err_note_class");
            }
            *class = typed.to_owned();
        }
        (NoteKind::Frame { value, .. }, VALUE) => *value = typed.trim().to_owned(),
        (NoteKind::Frame { datums, .. }, DATUMS) => *datums = parse_datums(typed),
        (NoteKind::Datum { letter }, LETTER) => *letter = typed.trim().to_uppercase(),
        (NoteKind::Text { text }, TEXT) => *text = typed.trim_end().to_owned(),
        _ => {}
    }
    Ok(())
}

/// Can it be written?
pub fn check(kind: &NoteKind) -> Result<(), &'static str> {
    match kind {
        NoteKind::Datum { letter } => {
            let letters = letter.chars().all(|c| c.is_ascii_uppercase());
            (letters && !letter.is_empty())
                .then_some(())
                .ok_or("err_drw_datum_letter")
        }
        NoteKind::Roughness { value } => (value.is_finite() && *value > 0.0)
            .then_some(())
            .ok_or("err_note_roughness"),
        NoteKind::Text { text } if text.trim().is_empty() => Err("err_note_text"),
        NoteKind::Text { text } if letters_missing(text).is_some() => Err("err_note_letters"),
        _ => Ok(()),
    }
}
