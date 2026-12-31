// SPDX-License-Identifier: AGPL-3.0-or-later
//! The notes on the part (docs/design/part-notes.md): read off the solid
//! after every update, and as lines for the view.

use super::Session;
use crate::part_notes::{self, Eye, Shown};
use glam::DVec3;

/// How a note stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoteState {
    Right,
    /// Its frame says something it cannot.
    Wrong,
    /// What it is about is gone.
    Lost,
}

/// A chain of a note in space.
#[derive(Clone, Debug, PartialEq)]
pub struct NoteLine {
    pub points: Vec<DVec3>,
    pub filled: bool,
    pub state: NoteState,
}

impl NoteState {
    pub fn of(shown: &Shown) -> NoteState {
        match (shown.lost.is_some(), shown.wrong.is_empty()) {
            (true, _) => NoteState::Lost,
            (_, false) => NoteState::Wrong,
            _ => NoteState::Right,
        }
    }
}

impl Session {
    pub(crate) fn refresh_part_notes(&mut self) {
        let units = self.cx.options.document_units;
        self.update.notes = part_notes::shown(&self.cx.doc, &self.cx.build, units);
        self.update.noted = self.cx.doc.state.notes.clone();
    }

    /// The notes of the part as it is now, in the order they were made.
    pub fn part_notes(&self) -> &[Shown] {
        &self.update.notes
    }

    /// The lines of the notes the view shows, for an eye there. The one whose
    /// window is open is drawn by the window.
    pub fn part_note_lines(&self, eye: Eye) -> Vec<NoteLine> {
        let open = match self.active_id() {
            Some("part_note") => self.cx.noting,
            _ => None,
        };
        let facing = self.update.noted.facing;
        let looked_at = |s: &Shown| !facing || part_notes::sight::faces(s.plane.normal(), eye.to);
        let shown = |s: &&Shown| !s.note.hidden && open != Some(s.note.id) && looked_at(s);
        let of = |s: &Shown| {
            let state = NoteState::of(s);
            let line = move |(points, filled)| NoteLine {
                points,
                filled,
                state,
            };
            let lines = part_notes::lines(s, eye);
            lines.into_iter().map(line).collect::<Vec<_>>()
        };
        self.update
            .notes
            .iter()
            .filter(shown)
            .flat_map(of)
            .collect()
    }
}
