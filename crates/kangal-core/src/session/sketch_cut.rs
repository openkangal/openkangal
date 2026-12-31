// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cut Part by Sketch Plane (docs/design/sketch-options.md): while a sketch is
//! edited, what lies in front of its plane is taken out of the picture, by the
//! live section of the view. The section the user had set comes back when the
//! toggle or the sketch ends. Nothing of the document changes.

use super::Session;
use crate::view_settings::{Cut, Keep, Section};

/// The section the sketch has set, and what it replaced.
#[derive(Clone, Copy)]
pub(crate) struct SketchCut {
    before: Section,
    set: Section,
}

impl Session {
    /// The section of the sketch being edited, when the toggle is on.
    fn wanted_sketch_cut(&self, before: Section) -> Option<Section> {
        if !self.cx.grid.cut_part {
            return None;
        }
        let plane = self.cx.sketch_plane(self.cx.active_sketch?)?;
        let mut cuts = before.cuts;
        for c in &mut cuts {
            c.on = false;
        }
        cuts[0] = Cut::new(plane.origin, plane.normal())?;
        Some(Section {
            on: true,
            cuts,
            keep: Keep::Common,
            caps: true,
            ..before
        })
    }

    /// Brings the live section in line with the toggle and the sketch being
    /// edited. A section the user changed meanwhile is theirs and stays.
    pub(super) fn follow_sketch_cut(&mut self) {
        let now = self.cx.view.section;
        let held = self.sketch_cut.filter(|h| h.set == now);
        let before = held.map_or(now, |h| h.before);
        match self.wanted_sketch_cut(before) {
            Some(_) if held.is_none() && self.sketch_cut.is_some() => {}
            Some(set) => {
                self.cx.view.section = set;
                self.sketch_cut = Some(SketchCut { before, set });
            }
            None => {
                if held.is_some() {
                    self.cx.view.section = before;
                }
                self.sketch_cut = None;
            }
        }
    }
}
