// SPDX-License-Identifier: AGPL-3.0-or-later
//! The notes on the part (docs/design/part-notes.md) as JSON.

use super::*;
use kangal_core::part_notes::{NoteKind, Shown};

pub(super) fn part_notes_json(s: &Session) -> Value {
    let one = |n: &Shown| {
        let kind = match &n.note.kind {
            NoteKind::Size { .. } => "size",
            NoteKind::Frame { .. } => "frame",
            NoteKind::Datum { .. } => "datum",
            NoteKind::Roughness { .. } => "roughness",
            NoteKind::Text { .. } => "text",
        };
        let word = |key: &str| kangal_core::i18n::tr(s.lang, key).to_owned();
        let wrong = |w: &kangal_core::part_notes::frame_check::Wrong| {
            word(w.key()).replace("{}", w.letter())
        };
        json!({
            "id": n.note.id,
            "kind": kind,
            "says": n.said,
            "at": n.anchor.to_array(),
            "faces": n.note.targets.len(),
            "plane": n.plane.name,
            "from_hole": n.from_hole,
            "hidden": n.note.hidden,
            "lost": n.lost.map(word),
            "wrong": n.wrong.iter().map(wrong).collect::<Vec<_>>(),
        })
    };
    s.part_notes().iter().map(one).collect()
}
