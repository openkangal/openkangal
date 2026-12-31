// SPDX-License-Identifier: AGPL-3.0-or-later
//! Kept tool paths made anew without their windows (docs/design/tool-paths.md,
//! "One program of several paths").

use super::clamped::Clamped;
use super::drill_program::DrillProgram;
use super::kept_path::{open, state, State};
use super::mill_program::MillProgram;
use super::program::Work;
use crate::command::{Command, Cx, SelItem};
use crate::i18n::tr;
use crate::naming::SubName;
use crate::shop_notes::KeptPath;

/// The commands whose paths go into a program together: tools with a flat end or
/// a cone, the part clamped with one face up.
pub fn is_joined(command: &str) -> bool {
    matches!(command, "make_drill_program" | "make_mill_program")
}

/// The tools of `path` with their moves and how the part lies, or why not.
/// What the windows remember and what is selected stay as they were.
pub fn made(cx: &mut Cx, path: &KeptPath) -> Result<(Vec<Work>, Clamped), String> {
    let word = |cx: &Cx, key| tr(cx.options.language, key).to_owned();
    match state(cx, path) {
        State::Same => {}
        State::Changed => return Err(word(cx, "pal_changed")),
        State::NoFace => return Err(word(cx, "pal_no_face")),
    }
    if !is_joined(&path.command) {
        return Err(word(cx, "joi_alone"));
    }
    let rows = cx.memory.rows.clone();
    let on = SelItem::Sub {
        feature: path.face.feature,
        name: SubName::Face(path.face),
    };
    let selected = std::mem::replace(&mut cx.selection, vec![on]);
    let out = begun(cx, path);
    cx.memory.rows = rows;
    cx.selection = selected;
    out
}

fn begun(cx: &mut Cx, path: &KeptPath) -> Result<(Vec<Work>, Clamped), String> {
    let lang = cx.options.language;
    let word = |key| tr(lang, key).to_owned();
    match open(cx, path).map_err(word)? {
        "make_drill_program" => {
            let mut own = DrillProgram::default();
            own.begin(cx).map_err(word)?;
            own.made()
        }
        _ => {
            let mut own = MillProgram::default();
            own.begin(cx).map_err(word)?;
            own.made()
        }
    }
}
