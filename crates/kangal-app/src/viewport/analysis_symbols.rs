// SPDX-License-Identifier: AGPL-3.0-or-later
//! The restraints and loads of an analysis over the part
//! (docs/design/analysis-document.md, "Symbols"). The session gives them as
//! segments (`Session::analysis_symbols`); here they are drawn bright with
//! a dark edge, so they can be read on any face, a selected one too, and
//! found under the cursor.

use super::*;
use kangal_core::command::{Symbol, SymbolKind};

const RESTRAINT: Color32 = Color32::from_rgb(60, 225, 255);
const LOAD: Color32 = Color32::from_rgb(255, 80, 235);
/// The edge around the lines, and around those of a selected symbol.
const EDGE: Color32 = Color32::from_rgb(12, 14, 22);
const SELECTED_EDGE: Color32 = Color32::WHITE;

impl Viewport {
    /// Draws `symbols`; the one of `hovered` in the preselection colour.
    pub(super) fn paint_symbols(
        &self,
        painter: &egui::Painter,
        session: &Session,
        center: Pos2,
        symbols: &[Symbol],
        hovered: Option<FeatureId>,
    ) {
        for s in symbols {
            let selected = s.item.is_some_and(|i| session.cx.is_selected(i));
            let ink = match s.kind {
                _ if selected => selected_ink(session),
                _ if s.item.is_some() && s.item == hovered => preselected_ink(session),
                SymbolKind::Restraint => RESTRAINT,
                SymbolKind::Load => LOAD,
            };
            let edge = if selected { SELECTED_EDGE } else { EDGE };
            let lines: Vec<([Pos2; 2], bool)> = (s.lines.iter())
                .map(|[a, b]| {
                    let hidden = self.point_hidden(session, center, a.lerp(*b, 0.5));
                    let at = |p: &DVec3| self.cam.project(center, *p).0;
                    ([at(a), at(b)], hidden)
                })
                .collect();
            // What a solid hides stays as a hint.
            for (l, _) in lines.iter().filter(|l| l.1) {
                painter.line_segment(*l, Stroke::new(1.0, ink.gamma_multiply(0.3)));
            }
            // The edges of all lines first: none crosses a bright line.
            for (l, _) in lines.iter().filter(|l| !l.1) {
                painter.line_segment(*l, Stroke::new(4.5, edge));
            }
            for (l, _) in lines.iter().filter(|l| !l.1) {
                painter.line_segment(*l, Stroke::new(2.0, ink));
            }
        }
    }

    /// The item of the symbol at `pos`: the nearest one with a line there
    /// that no solid hides.
    pub(super) fn pick_symbol(
        &self,
        session: &Session,
        center: Pos2,
        symbols: &[Symbol],
        pos: Pos2,
    ) -> Option<FeatureId> {
        let mut best: Option<(f32, FeatureId)> = None;
        for s in symbols {
            let Some(item) = s.item else { continue };
            for [a, b] in &s.lines {
                let at = |p: &DVec3| self.cam.project(center, *p).0;
                let d = dist_to_segment(pos, at(a), at(b));
                if d <= pick_radius(session)
                    && best.is_none_or(|(least, _)| d < least)
                    && !self.point_hidden(session, center, a.lerp(*b, 0.5))
                {
                    best = Some((d, item));
                }
            }
        }
        best.map(|b| b.1)
    }
}
