// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of a user pattern's places of its own: a filled face or a table
//! (docs/design/pattern-copies.md).

use crate::command::{Field, FieldValue, FileRequest, Pick};
use crate::doc::{FillKind, FillPlaces, Places, TablePlaces, UserPattern};
use crate::linked_files::is_kept_from_script;

const FROM: &str = "f_up_from";
const KIND: &str = "f_up_kind";
const STEP: &str = "f_up_step";
const BORDER: &str = "f_up_border";
const TO_MIDDLE: &str = "f_up_to_middle";
const ANGLE: &str = "f_up_angle";
const CENTRED: &str = "f_up_centred";
const OPEN: &str = "f_up_open";
const AGAIN: &str = "f_up_again";
const FILE: &str = "f_up_file";
const TABLE: &str = "f_up_table";
/// The box of what the places lie on.
pub const ON: &str = "f_up_on";

/// Where the places come from.
pub const SOURCES: &[&str] = &["up_from_points", "up_from_face", "up_from_table"];
/// How they lie on a face, in the order of [`FillKind::ALL`].
pub const KINDS: &[&str] = &["fill_square", "fill_hexagon", "fill_rings"];

fn row(key: &'static str, value: FieldValue) -> Field {
    Field { key, value }
}

/// The first row: where the places come from.
pub fn source_row(p: &UserPattern) -> Field {
    let selected = match p.places {
        None => 0,
        Some(Places::Fill(_)) => 1,
        Some(Places::Table(_)) => 2,
    };
    let options = SOURCES;
    row(FROM, FieldValue::Choice { options, selected })
}

/// The rows of the places; `on` is what their box shows, `active` whether the
/// next click goes there.
pub fn rows(places: &Places, on: Option<Pick>, active: bool) -> Vec<Field> {
    let slot = row(ON, FieldValue::Slot { filled: on, active });
    match places {
        Places::Fill(f) => {
            let kind = FieldValue::Choice {
                options: KINDS,
                selected: FillKind::ALL.iter().position(|k| *k == f.kind).unwrap_or(0),
            };
            vec![
                slot,
                row(KIND, kind),
                row(STEP, FieldValue::Length(f.step)),
                row(BORDER, FieldValue::Length(f.border)),
                row(TO_MIDDLE, FieldValue::Bool(f.to_middle)),
                row(ANGLE, FieldValue::Angle(f.angle)),
                row(CENTRED, FieldValue::Bool(f.centred)),
            ]
        }
        Places::Table(t) => {
            let mut rows = vec![
                row(OPEN, FieldValue::Button { enabled: true }),
                row(TABLE, FieldValue::Edit),
            ];
            if t.file.is_some() {
                rows.push(row(FILE, FieldValue::Text));
                rows.push(row(AGAIN, FieldValue::Button { enabled: true }));
            }
            rows.push(slot);
            rows
        }
    }
}

/// Is `key` the row the table is typed in?
pub fn is_table(key: &str) -> bool {
    key == TABLE
}

/// Takes a row's new value; `false` when `key` is another row.
pub fn set(p: &mut UserPattern, key: &str, value: &FieldValue) -> bool {
    if let (FROM, FieldValue::Choice { selected, .. }) = (key, value) {
        let same = matches!(
            (&p.places, *selected),
            (None, 0) | (Some(Places::Fill(_)), 1) | (Some(Places::Table(_)), 2)
        );
        if !same {
            p.places = match selected {
                1 => Some(Places::Fill(FillPlaces::default())),
                2 => Some(Places::Table(TablePlaces::default())),
                _ => None,
            };
            // The numbers of the copies mean other places now.
            p.skipped.clear();
        }
        return true;
    }
    let Some(Places::Fill(f)) = &mut p.places else {
        return false;
    };
    match (key, value) {
        (KIND, FieldValue::Choice { selected, .. }) => {
            f.kind = FillKind::ALL.get(*selected).copied().unwrap_or_default();
        }
        (STEP, FieldValue::Length(v)) => {
            // The border follows as half a step until it is typed.
            if f.border == f.step / 2.0 {
                f.border = v / 2.0;
            }
            f.step = *v;
        }
        (BORDER, FieldValue::Length(v)) => f.border = *v,
        (TO_MIDDLE, FieldValue::Bool(on)) => f.to_middle = *on,
        (ANGLE, FieldValue::Angle(v)) => f.angle = *v,
        (CENTRED, FieldValue::Bool(on)) => f.centred = *on,
        _ => return false,
    }
    true
}

/// The text of a row; `None` when `key` is another one.
pub fn text(p: &UserPattern, key: &str) -> Option<String> {
    let Some(Places::Table(t)) = &p.places else {
        return None;
    };
    match key {
        TABLE => Some(t.text.clone()),
        FILE => t.file.clone(),
        _ => None,
    }
}

/// Takes the table; `file` is where it was read from, if it was.
pub fn set_table(p: &mut UserPattern, text: &str, file: Option<String>) {
    if let Some(Places::Table(t)) = &mut p.places {
        if t.text != text || file.is_some() {
            t.file = file;
        }
        text.clone_into(&mut t.text);
    }
}

/// What a button of the table asks the front end for.
pub fn request(p: &UserPattern, key: &str) -> Option<FileRequest> {
    let Some(Places::Table(t)) = &p.places else {
        return None;
    };
    match key {
        OPEN => Some(FileRequest::Text {
            field: TABLE,
            extensions: &["csv", "txt", "tsv"],
        }),
        AGAIN => Some(FileRequest::TextAgain {
            field: TABLE,
            // A macro reaches no other computer.
            location: t.file.clone().filter(|f| !is_kept_from_script(f))?,
        }),
        _ => None,
    }
}

/// What is still missing, as the key OK says.
pub fn missing(places: &Places) -> Option<&'static str> {
    match places {
        Places::Fill(f) if f.face.is_none() => Some("err_pattern_no_face"),
        Places::Table(t) if t.text.trim().is_empty() => Some("err_pattern_table_empty"),
        _ => None,
    }
}
