// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool paths kept with the part (docs/design/tool-paths.md, "Kept with the
//! part"): the face, the rows of the window as they were, and a print of the
//! part. The path itself is not kept: it is made anew from them.

use super::{drill_program, form_program, mill_program, program, turned_table, turning_program};
use crate::command::{Command, Cx, Field, FieldValue};
use crate::doc::Document;
use crate::drawing::fingerprint;
use crate::drawing_generate::holes_of;
use crate::i18n::Lang;
use crate::naming::{FaceName, SubName};
use crate::shop_notes::{KeptPath, KeptValue};

const KEEP: &str = "f_tpa_keep";
const NAME: &str = "f_tpa_name";
/// Not rows of a window: what the list hands over to it.
const OPENED: &str = "f_tpa_opened";
const LEFT_OUT: &str = "f_tpa_left_out";
const AWAY: &str = "f_tpa_kept_away";
const TURNS: &str = "f_tpa_kept_turns";

/// What is kept beside the face and the rows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Besides {
    /// Rows of a list that were left out.
    pub left_out: Vec<usize>,
    /// Faces to keep away from.
    pub away: Vec<SubName>,
    pub most_turns: Option<f64>,
}

/// How a path stands to the part as it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Same,
    /// The part is another now: the path is to be looked at again.
    Changed,
    /// The face it was made on is gone.
    NoFace,
}

/// Changes with the body of `face` and with the holes told in the part.
/// `None`: there is no such face.
fn print(cx: &Cx, face: &FaceName) -> Option<String> {
    let shape = cx.build.shape(face.feature)?;
    shape.resolve(&SubName::Face(*face)).ok()?;
    let solid = &shape.solid;
    let faces: Vec<_> = solid.faces.iter().map(|f| &f.surface).collect();
    let holes = holes_of(&cx.doc, &cx.build);
    let text = format!("{:.5?} {faces:.5?} {holes:.5?}", solid.vertices);
    Some(fingerprint(&text))
}

pub fn state(cx: &Cx, path: &KeptPath) -> State {
    match print(cx, &path.face) {
        None => State::NoFace,
        Some(now) if now == path.print => State::Same,
        Some(_) => State::Changed,
    }
}

/// The rows of a command that are kept, in the order they are set again.
fn keys(command: &str) -> Option<(&'static str, Vec<&'static str>)> {
    let mill = program::KEPT;
    Some(match command {
        "make_drill_program" => ("make_drill_program", [drill_program::KEPT, mill].concat()),
        "make_mill_program" => ("make_mill_program", [mill_program::KEPT, mill].concat()),
        "make_form_program" => (
            "make_form_program",
            [form_program::KEPT, mill, turned_table::KEPT].concat(),
        ),
        "make_turning_program" => (
            "make_turning_program",
            [turning_program::KEPT, turning_program::OF_PART].concat(),
        ),
        _ => return None,
    })
}

/// Is there all a path cannot be made without, or would be another one?
fn is_whole(path: &KeptPath) -> bool {
    match path.command.as_str() {
        "make_turning_program" => {
            let bar = turning_program::OF_PART[0];
            path.most_turns.is_some_and(|n| n >= 1.0) && path.rows.contains_key(bar)
        }
        _ => !path.rows.is_empty(),
    }
}

fn stored(command: &dyn Command, field: &Field) -> Option<KeptValue> {
    Some(match &field.value {
        FieldValue::Length(v) => KeptValue::Length(*v),
        FieldValue::Angle(v) => KeptValue::Angle(*v),
        FieldValue::Number(v) => KeptValue::Number(*v),
        FieldValue::Integer { value, .. } => KeptValue::Integer(*value),
        FieldValue::Choice { selected, .. } => KeptValue::Choice(*selected),
        FieldValue::Bool(on) => KeptValue::Flag(*on),
        FieldValue::Edit => KeptValue::Text(command.text(field.key, Lang::En)),
        _ => return None,
    })
}

fn shown(value: &KeptValue) -> (FieldValue, String) {
    let value = match value {
        KeptValue::Length(v) => FieldValue::Length(*v),
        KeptValue::Angle(v) => FieldValue::Angle(*v),
        KeptValue::Number(v) => FieldValue::Number(*v),
        KeptValue::Integer(v) => FieldValue::Integer {
            value: *v,
            min: i64::MIN,
            max: i64::MAX,
        },
        KeptValue::Choice(selected) => FieldValue::Choice {
            options: &[],
            selected: *selected,
        },
        KeptValue::Flag(on) => FieldValue::Bool(*on),
        KeptValue::Text(text) => return (FieldValue::Edit, text.clone()),
    };
    (value, String::new())
}

/// Puts the rows of `path` where its window takes them from when it opens;
/// answers the command to run, or why it cannot be opened.
pub fn open(cx: &mut Cx, path: &KeptPath) -> Result<&'static str, &'static str> {
    let (id, keys) = keys(&path.command).ok_or("err_pal_unknown")?;
    if !is_whole(path) {
        return Err("err_pal_lacks");
    }
    let away = serde_json::to_string(&path.away).map_err(|_| "err_pal_lacks")?;
    let rows = cx.memory.rows.entry(id).or_default();
    for key in keys {
        let Some(value) = path.rows.get(key) else {
            // Kept before there were lists of steps: those of the last time
            // would make another path of it.
            rows.retain(|r| r.0 != key || key != drill_program::STEPS);
            continue;
        };
        let (value, text) = shown(value);
        rows.retain(|r| r.0 != key);
        rows.push((key, value, text));
    }
    rows.retain(|r| ![OPENED, LEFT_OUT, AWAY, TURNS].contains(&r.0));
    rows.push((OPENED, FieldValue::Edit, path.name.clone()));
    rows.push((AWAY, FieldValue::Edit, away));
    if let Some(turns) = path.most_turns {
        rows.push((TURNS, FieldValue::Edit, turns.to_string()));
    }
    let out: Vec<String> = path.left_out.iter().map(usize::to_string).collect();
    rows.push((LEFT_OUT, FieldValue::Edit, out.join(" ")));
    Ok(id)
}

/// The rows with which a path is kept.
pub struct Keeping {
    on: bool,
    name: String,
    /// The kept path the window was opened on.
    opened: Option<String>,
}

impl Default for Keeping {
    fn default() -> Self {
        Keeping {
            on: true,
            name: String::new(),
            opened: None,
        }
    }
}

impl Keeping {
    /// What the list handed over to the window `id`, beside its rows.
    pub fn begin(&mut self, cx: &mut Cx, id: &'static str) -> Besides {
        let Some(rows) = cx.memory.rows.get_mut(id) else {
            return Besides::default();
        };
        let mut take = |key: &str| {
            let at = rows.iter().position(|r| r.0 == key)?;
            Some(rows.remove(at).2)
        };
        let out = take(LEFT_OUT).unwrap_or_default();
        let away = take(AWAY).unwrap_or_default();
        let turns = take(TURNS).unwrap_or_default();
        self.opened = take(OPENED);
        if let Some(name) = &self.opened {
            self.on = true;
            self.name.clone_from(name);
        }
        let numbers = out.split_whitespace();
        Besides {
            left_out: numbers.filter_map(|n| n.parse().ok()).collect(),
            away: serde_json::from_str(&away).unwrap_or_default(),
            most_turns: turns.parse().ok(),
        }
    }

    /// Is the window on a kept path?
    pub fn is_opened(&self) -> bool {
        self.opened.is_some()
    }

    pub fn rows(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let mut out = vec![row(KEEP, FieldValue::Bool(self.on))];
        if self.on {
            out.push(row(NAME, FieldValue::Edit));
        }
        out
    }

    /// Was `key` one of these rows?
    pub fn set(&mut self, key: &str, value: &FieldValue) -> bool {
        if let (KEEP, FieldValue::Bool(on)) = (key, value) {
            self.on = *on;
        }
        matches!(key, KEEP | NAME)
    }

    pub fn text(&self, key: &str) -> Option<String> {
        (key == NAME).then(|| self.name.clone())
    }

    pub fn set_text(&mut self, key: &str, text: &str) -> bool {
        if key == NAME {
            self.name = text.trim().to_owned();
        }
        key == NAME
    }

    /// A name no other path has, from `base`, unless one was typed.
    pub fn propose(&mut self, doc: &Document, base: &str) {
        if !self.name.is_empty() {
            return;
        }
        let paths = &doc.state.shop.paths;
        let free = |name: &String| paths.iter().all(|p| p.name != *name);
        let mut names = (1..).map(|n| format!("{base} {n}"));
        self.name = names.find(free).unwrap_or_default();
    }

    /// Keeps `command` on `face` with the part, over the one it was opened on
    /// or one of the same name.
    pub fn keep(&mut self, cx: &mut Cx, command: &dyn Command, face: &FaceName, besides: Besides) {
        if !self.on || self.name.is_empty() {
            return;
        }
        let (Some((id, keys)), Some(print)) = (keys(command.id()), print(cx, face)) else {
            return;
        };
        let fields = command.fields();
        let of = |key: &&'static str| fields.iter().find(|f| f.key == *key);
        let rows = keys.iter().filter_map(of);
        let rows = rows.filter_map(|f| Some((f.key.to_owned(), stored(command, f)?)));
        let path = KeptPath {
            name: self.name.clone(),
            command: id.to_owned(),
            face: *face,
            print,
            left_out: besides.left_out,
            away: besides.away,
            most_turns: besides.most_turns,
            rows: rows.collect(),
        };
        let mut paths = cx.doc.state.shop.paths.clone();
        let was = self.opened.replace(self.name.clone());
        let at = was.and_then(|was| paths.iter().position(|p| p.name == was));
        let at = at.or_else(|| paths.iter().position(|p| p.name == path.name));
        match at {
            Some(at) => {
                paths[at] = path;
                // Renamed onto another one: that one is replaced too.
                let own = paths[at].clone();
                let mut k = 0;
                paths.retain(|p| {
                    k += 1;
                    k - 1 == at || p.name != own.name
                });
            }
            None => paths.push(path),
        }
        if paths != cx.doc.state.shop.paths {
            cx.doc.checkpoint();
            cx.doc.state.shop.paths = paths;
        }
    }
}
