// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of a feature control frame (docs/design/
//! product-drawing-options.md), the same when it is made and when it is
//! edited: characteristic, value, zone, modifier and datums, and under More
//! the all-around circle and a second line.

use super::dim_rows::{choice, edit, flag};
use crate::command::{more_heading, Field, FieldValue};
use crate::drawing_dim::{self as dd, FrameLine, NoteKind};
use crate::i18n::{tr, Lang};
use crate::part_notes::frame_check::{Known, Wrong};

/// The material modifiers a tolerance frame offers.
pub const MODIFIER_KEYS: &[&str] = &["drw_gdt_mod_none", "drw_gdt_mod_max", "drw_gdt_mod_least"];
const MODIFIER_LETTERS: [Option<&str>; 3] = [None, Some("M"), Some("L")];

/// The rows a new frame takes from the last one.
pub(super) const KEPT: &[&str] = &[
    "f_drw_gdt_characteristic",
    "f_drw_gdt_value",
    "f_drw_gdt_diameter",
    "f_drw_gdt_modifier",
    "f_drw_gdt_datums",
];

/// What a new frame says: position, the most used one.
pub(super) fn new_frame() -> NoteKind {
    NoteKind::Frame {
        characteristic: dd::CHARACTERISTICS[9].0.to_owned(),
        diameter_zone: false,
        value: "0.1".into(),
        datums: vec!["A".into()],
        modifier: None,
        all_around: false,
        second: None,
        marks: Vec::new(),
        ball_zone: false,
        above: String::new(),
        below: String::new(),
    }
}

/// The row that says what is wrong with a frame.
pub(super) const WRONG: &str = "f_drw_gdt_wrong";

/// `wrong` in words.
pub(crate) fn why(wrong: &[Wrong], lang: Lang) -> Vec<String> {
    let of = |w: &Wrong| tr(lang, w.key()).replace("{}", w.letter());
    wrong.iter().map(of).collect()
}

/// The datums of the drawing in work.
pub(super) fn letters(cx: &crate::command::Cx) -> Vec<Known> {
    let drawing = cx.doc.drawing();
    drawing.map_or_else(Vec::new, |d| dd::datum_letters(d.views()))
}

/// The row [`WRONG`], while there is something to say. It only warns: what
/// is meant may be known to the person alone.
pub(super) fn wrong_row(kind: &NoteKind, letters: &[Known]) -> Option<Field> {
    let wrong = dd::frame_faults(kind, letters, None);
    (!wrong.is_empty()).then_some(Field {
        key: WRONG,
        value: FieldValue::Text,
    })
}

pub(super) fn wrong_text(kind: &NoteKind, letters: &[Known], lang: Lang) -> String {
    why(&dd::frame_faults(kind, letters, None), lang).join("\n")
}

/// Can it be written?
pub(super) fn check(kind: &NoteKind) -> Result<(), &'static str> {
    match kind {
        NoteKind::Frame { value, second, .. } => {
            let empty = value.trim().is_empty()
                || second.as_ref().is_some_and(|l| l.value.trim().is_empty());
            if empty {
                return Err("err_drw_gdt_value");
            }
        }
        NoteKind::Datum { letter } => {
            if letter.is_empty() || !letter.chars().all(|c| c.is_ascii_alphabetic()) {
                return Err("err_drw_datum_letter");
            }
        }
        NoteKind::Said { .. } => return Err("err_drw_note_of_part"),
    }
    Ok(())
}

fn characteristic_row(key: &'static str, name: &str) -> Field {
    let i = dd::characteristic_index(name).unwrap_or(9);
    choice(key, dd::CHARACTERISTIC_KEYS, i)
}

pub(super) fn fields(kind: &NoteKind, out: &mut Vec<Field>) {
    let NoteKind::Frame {
        characteristic,
        diameter_zone,
        modifier,
        all_around,
        second,
        ball_zone,
        ..
    } = kind
    else {
        if matches!(kind, NoteKind::Datum { .. }) {
            out.push(edit("f_drw_datum_letter"));
        }
        return;
    };
    let m = MODIFIER_LETTERS
        .iter()
        .position(|m| *m == modifier.as_deref())
        .unwrap_or(0);
    out.extend([
        characteristic_row("f_drw_gdt_characteristic", characteristic),
        edit("f_drw_gdt_value"),
        flag("f_drw_gdt_diameter", *diameter_zone),
        choice("f_drw_gdt_modifier", MODIFIER_KEYS, m),
        edit("f_drw_gdt_datums"),
        more_heading(),
        edit("f_drw_gdt_marks"),
        flag("f_drw_gdt_ball", *ball_zone),
        edit("f_drw_gdt_above"),
        edit("f_drw_gdt_below"),
        flag("f_drw_gdt_all_around", *all_around),
        flag("f_drw_gdt_second", second.is_some()),
    ]);
    if let Some(l) = second {
        out.extend([
            characteristic_row("f_drw_gdt_characteristic2", &l.characteristic),
            edit("f_drw_gdt_value2"),
            flag("f_drw_gdt_diameter2", l.diameter_zone),
            edit("f_drw_gdt_datums2"),
            edit("f_drw_gdt_marks2"),
        ]);
    }
}

pub(super) fn set_field(kind: &mut NoteKind, key: &str, value: FieldValue) {
    let NoteKind::Frame {
        characteristic,
        diameter_zone,
        value: first,
        datums,
        modifier,
        all_around,
        second,
        ball_zone,
        ..
    } = kind
    else {
        return;
    };
    let name = |i: usize| dd::CHARACTERISTICS[i.min(13)].0.to_owned();
    match (key, value) {
        ("f_drw_gdt_characteristic", FieldValue::Choice { selected, .. }) => {
            *characteristic = name(selected)
        }
        // The zone is one or the other.
        ("f_drw_gdt_diameter", FieldValue::Bool(b)) => {
            *diameter_zone = b;
            *ball_zone &= !b;
        }
        ("f_drw_gdt_ball", FieldValue::Bool(b)) => {
            *ball_zone = b;
            *diameter_zone &= !b;
        }
        ("f_drw_gdt_modifier", FieldValue::Choice { selected, .. }) => {
            *modifier = MODIFIER_LETTERS[selected.min(2)].map(str::to_owned)
        }
        ("f_drw_gdt_all_around", FieldValue::Bool(b)) => *all_around = b,
        // A second line starts as the first.
        ("f_drw_gdt_second", FieldValue::Bool(true)) => {
            second.get_or_insert_with(|| FrameLine {
                characteristic: characteristic.clone(),
                diameter_zone: *diameter_zone,
                value: first.clone(),
                datums: datums.clone(),
                marks: Vec::new(),
            });
        }
        ("f_drw_gdt_second", FieldValue::Bool(false)) => *second = None,
        ("f_drw_gdt_characteristic2", FieldValue::Choice { selected, .. }) => {
            if let Some(l) = second {
                l.characteristic = name(selected);
            }
        }
        ("f_drw_gdt_diameter2", FieldValue::Bool(b)) => {
            if let Some(l) = second {
                l.diameter_zone = b;
            }
        }
        _ => {}
    }
}

pub(super) fn text(kind: &NoteKind, key: &str) -> String {
    match (kind, key) {
        (NoteKind::Datum { letter }, "f_drw_datum_letter") => letter.clone(),
        (NoteKind::Frame { value, .. }, "f_drw_gdt_value") => value.clone(),
        (NoteKind::Frame { datums, .. }, "f_drw_gdt_datums") => datums.join(" "),
        (NoteKind::Frame { marks, .. }, "f_drw_gdt_marks") => marks.join(" "),
        (NoteKind::Frame { above, .. }, "f_drw_gdt_above") => above.clone(),
        (NoteKind::Frame { below, .. }, "f_drw_gdt_below") => below.clone(),
        (
            NoteKind::Frame {
                second: Some(l), ..
            },
            "f_drw_gdt_value2",
        ) => l.value.clone(),
        (
            NoteKind::Frame {
                second: Some(l), ..
            },
            "f_drw_gdt_datums2",
        ) => l.datums.join(" "),
        (
            NoteKind::Frame {
                second: Some(l), ..
            },
            "f_drw_gdt_marks2",
        ) => l.marks.join(" "),
        _ => String::new(),
    }
}

pub(super) fn set_text(kind: &mut NoteKind, key: &str, text: &str) -> Result<(), &'static str> {
    let marks_of = || dd::parse_marks(text).ok_or("err_drw_gdt_marks");
    match (kind, key) {
        (NoteKind::Datum { letter }, "f_drw_datum_letter") => *letter = text.trim().to_uppercase(),
        (NoteKind::Frame { value, .. }, "f_drw_gdt_value") => *value = text.trim().to_owned(),
        (NoteKind::Frame { datums, .. }, "f_drw_gdt_datums") => *datums = dd::parse_datums(text),
        (NoteKind::Frame { marks, .. }, "f_drw_gdt_marks") => *marks = marks_of()?,
        (NoteKind::Frame { above, .. }, "f_drw_gdt_above") => *above = text.trim().to_owned(),
        (NoteKind::Frame { below, .. }, "f_drw_gdt_below") => *below = text.trim().to_owned(),
        (
            NoteKind::Frame {
                second: Some(l), ..
            },
            "f_drw_gdt_value2",
        ) => l.value = text.trim().to_owned(),
        (
            NoteKind::Frame {
                second: Some(l), ..
            },
            "f_drw_gdt_datums2",
        ) => l.datums = dd::parse_datums(text),
        (
            NoteKind::Frame {
                second: Some(l), ..
            },
            "f_drw_gdt_marks2",
        ) => l.marks = marks_of()?,
        _ => {}
    }
    Ok(())
}
