// SPDX-License-Identifier: AGPL-3.0-or-later
//! The source cards of the map: what studies are computed on, the geometry,
//! a material, a mesh (docs/design/study-map.md, "Source cards"). The user
//! puts them on the map; what is used and stands on none is shown by one
//! more, so that no wire comes from nowhere.

use super::layout::{source_key, HEADER, PAD, ROW, UNPLACED};
use super::wires::Output;
use super::{Asked, Chosen, Drag};
use crate::app::node_canvas::BoxId;
use crate::app::App;
use crate::icons;
use eframe::egui::{self, pos2, vec2, Align2, FontId, Rect, Sense, Stroke, StrokeKind};
use kangal_core::i18n::tr;
use kangal_core::study_map::{MapEdit, Source, SourceCard};

/// The middle of row `n`, below the top of the card.
pub(super) fn row_at(n: usize) -> f32 {
    HEADER + ROW * (n as f32 + 0.5)
}

/// Takes `card` off the map, with its wires.
pub(super) fn removal(card: &SourceCard) -> MapEdit {
    let wires = |r: &Source| {
        let what = r.base.what();
        r.studies.iter().map(|s| (what, *s)).collect::<Vec<_>>()
    };
    match card.id {
        Some(id) => MapEdit::Remove(id),
        None => MapEdit::Disconnect(card.rows.iter().flat_map(wires).collect()),
    }
}

/// `card` stands at `at` from now on.
pub(super) fn moving(card: &SourceCard, at: [f64; 2]) -> MapEdit {
    match card.id {
        Some(id) => MapEdit::Move(vec![(id, at)]),
        // The user took it into the hand: now it is one of theirs.
        None => MapEdit::Place {
            rows: card.rows.iter().map(|r| r.base).collect(),
            at,
        },
    }
}

impl App {
    pub(super) fn show_source(
        &mut self,
        ui: &mut egui::Ui,
        card: &SourceCard,
        rect: Rect,
        asked: &mut Vec<Asked>,
    ) {
        let zoom = self.study_map.cam.zoom;
        let lang = self.session.lang;
        let visuals = ui.visuals().clone();
        let painter = ui.painter().clone();
        let corner = 6.0 * zoom;
        let key = source_key(card);
        // Below its rows: a click anywhere takes the card.
        let id = egui::Id::unique(("study_source", key));
        let whole = ui.interact(rect, id, Sense::click_and_drag());
        painter.rect_filled(rect, corner, visuals.window_fill);
        let font = |size: f32| FontId::proportional(size * zoom);
        let strong = visuals.strong_text_color();
        let head = Rect::from_min_size(rect.min, vec2(rect.width(), HEADER * zoom));
        let size = 18.0 * zoom;
        let middle = head.left_center() + vec2(PAD * zoom + 0.5 * size, 0.0);
        let icon = Rect::from_center_size(middle, vec2(size, size));
        icons::paint("ana_part", &painter, icon, strong, true);
        let name = tr(lang, "map_source");
        let at = pos2(icon.right() + PAD * zoom, head.center().y);
        painter.text(at, Align2::LEFT_CENTER, name, font(14.0), strong);
        for (n, row) in card.rows.iter().enumerate() {
            let y = rect.top() + (row_at(n) - 0.5 * ROW) * zoom;
            let strip = Rect::from_min_size(pos2(rect.left(), y), vec2(rect.width(), ROW * zoom));
            self.source_row(ui, key, row, strip, asked);
        }
        let edge = match self.study_map.chosen == Some(Chosen::Card(key)) {
            true => Stroke::new(2.0, visuals.selection.stroke.color),
            false => Stroke::new(1.0, visuals.weak_text_color()),
        };
        painter.rect_stroke(rect, corner, edge, StrokeKind::Outside);
        self.source_events(card, whole, asked);
    }

    fn source_events(&mut self, card: &SourceCard, whole: egui::Response, asked: &mut Vec<Asked>) {
        let lang = self.session.lang;
        let key = source_key(card);
        whole.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Button, true, tr(lang, "map_source"))
        });
        if whole.clicked() || whole.secondary_clicked() || whole.drag_started() {
            self.study_map.chosen = Some(Chosen::Card(key));
        }
        if whole.dragged_by(egui::PointerButton::Primary) {
            self.drag_card(key, whole.drag_delta());
        }
        whole.context_menu(|ui| {
            if ui.button(tr(lang, "map_remove")).clicked() {
                asked.push(Asked::Edit(removal(card)));
                ui.close();
            }
        });
        whole.on_hover_text(tr(lang, "map_source_tip"));
    }

    /// A click opens its dialog; a drag leads it to a study.
    fn source_row(
        &mut self,
        ui: &mut egui::Ui,
        key: BoxId,
        row: &Source,
        strip: Rect,
        asked: &mut Vec<Asked>,
    ) {
        let zoom = self.study_map.cam.zoom;
        let id = egui::Id::unique(("study_source", key, row.base));
        let resp = ui.interact(strip.shrink2(vec2(1.0, 0.0)), id, Sense::click_and_drag());
        let words = [tr(self.session.lang, "map_source"), row.name, &row.text].join(" ");
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &words));
        let visuals = ui.visuals();
        let painter = ui.painter();
        if resp.hovered() {
            painter.rect_filled(strip, 0.0, visuals.widgets.hovered.weak_bg_fill);
        }
        let pad = PAD * zoom;
        let left = strip.left_center() + vec2(pad, 0.0);
        let font = FontId::proportional(13.0 * zoom);
        let colour = visuals.text_color();
        let name = painter.text(left, Align2::LEFT_CENTER, row.name, font.clone(), colour);
        let room = strip.right() - pad - name.right() - pad;
        let weak = visuals.weak_text_color();
        let text = super::card::short(ui, &row.text, font, weak, room.max(0.0), 1);
        let at = strip.right_center() - vec2(pad + text.size().x, 0.5 * text.size().y);
        painter.galley(at, text, weak);
        painter.circle_filled(strip.right_center(), 3.5 * zoom, weak);
        if resp.drag_started_by(egui::PointerButton::Primary) {
            self.study_map.drag = Drag::Wire {
                from: Output::Source(key, row.base),
                start: self.study_map.cam.to_graph(strip.right_center()),
            };
        }
        if resp.clicked() {
            asked.push(Asked::Source(row.base));
        }
        resp.on_hover_text(&row.text);
    }
}

/// The card an edit names for box `key`; none for what was not put on the
/// map.
pub(super) fn card_id(key: BoxId) -> Option<kangal_core::analysis::ItemId> {
    (key != UNPLACED).then_some(key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_core::analysis::{Base, Shared};
    use kangal_core::study_map::Step;

    #[test]
    fn a_card_nobody_put_there_goes_by_its_wires() {
        let row = |base, step, studies| Source {
            base,
            step,
            name: "",
            text: String::new(),
            studies,
        };
        let mut card = SourceCard {
            id: None,
            place: None,
            rows: vec![
                row(Base::Geometry, Step::Geometry, vec![1, 2]),
                row(Base::Mesh(3), Step::Mesh, vec![2]),
            ],
        };
        let cut = [
            (Shared::Geometry, 1),
            (Shared::Geometry, 2),
            (Shared::Mesh, 2),
        ];
        assert_eq!(removal(&card), MapEdit::Disconnect(cut.to_vec()));
        let rows = vec![Base::Geometry, Base::Mesh(3)];
        let at = [5.0, 6.0];
        assert_eq!(moving(&card, at), MapEdit::Place { rows, at });
        card.id = Some(9);
        assert_eq!(removal(&card), MapEdit::Remove(9));
        assert_eq!(moving(&card, at), MapEdit::Move(vec![(9, at)]));
    }
}
