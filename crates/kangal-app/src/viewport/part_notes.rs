// SPDX-License-Identifier: AGPL-3.0-or-later
//! The notes on the part in the view: on top of the solid, so that they can
//! be read from everywhere (docs/design/part-notes.md, "In the view").

use super::*;
use kangal_core::part_notes::Eye;
use kangal_core::session::NoteState;

/// A note that is lost or says something it cannot.
const LOST: Color32 = Color32::from_rgb(214, 48, 49);
const WRONG: Color32 = Color32::from_rgb(217, 119, 6);

impl Viewport {
    pub(super) fn paint_part_notes(
        &self,
        painter: &egui::Painter,
        session: &Session,
        center: Pos2,
    ) {
        if session.part_notes().is_empty() || self.cam.scale <= 0.0 {
            return;
        }
        let back = self.cam.rot.inverse();
        let eye = Eye {
            to: back * DVec3::Z,
            right: back * DVec3::X,
            point: 1.0 / self.cam.scale,
        };
        for line in session.part_note_lines(eye) {
            let ink = match line.state {
                NoteState::Right => palette(session).measure,
                NoteState::Wrong => WRONG,
                NoteState::Lost => LOST,
            };
            let at = |p: &DVec3| self.cam.project(center, *p).0;
            let points: Vec<Pos2> = line.points.iter().map(at).collect();
            painter.add(match line.filled {
                true => egui::Shape::convex_polygon(points, ink, Stroke::NONE),
                false => egui::Shape::line(points, Stroke::new(1.2, ink)),
            });
        }
    }
}
