// SPDX-License-Identifier: AGPL-3.0-or-later
//! The canvas of the map: moving about on it, what is dragged across it, and
//! its cards and wires.

use super::layout::{source_key, Places};
use super::source;
use super::wires::{cut, Carried, Ink, Placed};
use super::{Asked, Chosen, Drag, Read, MESSAGE_SECONDS};
use crate::app::node_canvas::{paint_grid, paint_loose_wire, BoxId, Camera};
use crate::app::App;
use eframe::egui::{self, Align2, FontId, Key, Rect, Sense, Stroke};
use kangal_core::analysis::{ItemId, Shared};
use kangal_core::i18n::tr;
use kangal_core::study_map::{MapEdit, StudyMap};
use std::collections::BTreeMap;

fn on_screen(cam: &Camera, r: &Rect) -> Rect {
    Rect::from_min_size(cam.to_screen(r.min), r.size() * cam.zoom)
}

impl App {
    pub(super) fn map_canvas(&mut self, ui: &mut egui::Ui, asked: &mut Vec<Asked>) {
        // Taken for the frame: the cards ask the session meanwhile.
        let Some(read) = self.study_map.read.take() else {
            return;
        };
        let map = &read.map;
        let rect = ui.available_rect_before_wrap();
        self.study_map.rect = Some(rect);
        self.viewport.set_rect(rect);
        self.study_map.cam.origin = rect.min;
        if std::mem::take(&mut self.study_map.fit_asked) {
            self.study_map.cam.fit(read.bounds(), rect);
        }
        self.reveal_new(&read, rect);
        let id = egui::Id::unique("study_map_canvas");
        let canvas = ui.interact(rect, id, Sense::click_and_drag());
        self.branch_off(ui, &canvas);
        let branching = matches!(self.study_map.drag, Drag::Wire { .. });
        let panning = !branching && canvas.dragged_by(egui::PointerButton::Primary);
        self.study_map.cam.navigate(ui, &canvas, panning);

        let placed = self.boxes(&read.places);
        let cam = self.study_map.cam;
        let boxes: BTreeMap<BoxId, Rect> =
            (placed.iter().map(|(id, r)| (*id, on_screen(&cam, r)))).collect();
        let all = Placed {
            map,
            boxes: &placed,
        };
        self.study_map.wires.update(&all, &read.key);
        if self.study_map.wires.is_rough() {
            ui.ctx().request_repaint();
        }
        let painter = ui.painter().with_clip_rect(rect);
        let visuals = ui.visuals().clone();
        painter.rect_filled(rect, 0.0, visuals.extreme_bg_color);
        let line = visuals.weak_text_color().gamma_multiply(0.18);
        paint_grid(&painter, rect, &self.study_map.cam, line);
        let ink = Ink::of(&visuals);
        let chosen = self.study_map.chosen;
        self.study_map.wires.paint(&painter, &cam, chosen, &ink);
        if canvas.clicked() || canvas.secondary_clicked() {
            let at = canvas.interact_pointer_pos();
            let near = at.map_or(Vec::new(), |p| self.study_map.wires.at(p, &cam));
            let near: Vec<_> = near.into_iter().cloned().collect();
            self.study_map.chosen = near.first().map(|l| l.chosen());
            self.study_map.cuts = near;
        }
        self.wire_menu(&canvas, asked);

        let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(rect));
        inner.set_clip_rect(rect);
        if boxes.is_empty() {
            let text = tr(self.session.lang, "map_empty");
            let font = FontId::proportional(15.0);
            let colour = visuals.weak_text_color();
            painter.text(rect.center(), Align2::CENTER_CENTER, text, font, colour);
        }
        for card in &map.sources {
            if let Some(at) = boxes.get(&source_key(card)) {
                self.show_source(&mut inner, card, *at, asked);
            }
        }
        for card in &map.cards {
            if let Some(at) = boxes.get(&card.id) {
                self.show_card(&mut inner, &read, card, *at, asked);
            }
        }
        let cards: Vec<Rect> = boxes.values().copied().collect();
        let wires = &self.study_map.wires;
        wires.paint_names(&painter, &cam, &cards, &ink);
        self.drag_on_map(ui, &read, &boxes, asked);
        self.map_keys(ui, map, asked);
        self.study_map.read = Some(read);
        self.map_choice(ui, asked);
        self.map_message(ui, rect);
    }

    /// A new card, or a source card that made way, is not wholly in sight:
    /// then all are shown.
    fn reveal_new(&mut self, read: &Read, rect: Rect) {
        let new = std::mem::take(&mut self.study_map.new);
        if new.is_empty() {
            return;
        }
        let cam = &mut self.study_map.cam;
        let is_hidden = |r: &Rect| !rect.contains_rect(on_screen(cam, r));
        if (new.iter().filter_map(|id| read.places.get(id))).any(is_hidden) {
            cam.fit(read.bounds(), rect);
        }
    }

    /// A drag that begins on a wire leads what it carries to one more
    /// study.
    fn branch_off(&mut self, ui: &egui::Ui, canvas: &egui::Response) {
        if !canvas.drag_started_by(egui::PointerButton::Primary) {
            return;
        }
        let Some(p) = ui.input(|i| i.pointer.press_origin()) else {
            return;
        };
        let view = &mut self.study_map;
        let output = view.wires.at(p, &view.cam).first().map(|l| l.output);
        if let Some(from) = output {
            view.drag = Drag::Wire {
                from,
                start: view.cam.to_graph(p),
            };
        }
    }

    /// All boxes in units of the map, the dragged one where the pointer has
    /// it.
    fn boxes(&self, places: &Places) -> Places {
        let mut all = places.clone();
        if let Drag::Card(id, by) = &self.study_map.drag {
            if let Some(own) = all.get_mut(id) {
                *own = own.translate(*by);
            }
        }
        all
    }

    /// Box `id` was dragged `by` on screen.
    pub(super) fn drag_card(&mut self, id: BoxId, by: egui::Vec2) {
        let by = by / self.study_map.cam.zoom;
        let so_far = match &self.study_map.drag {
            Drag::Card(own, so_far) if *own == id => *so_far,
            _ => egui::Vec2::ZERO,
        };
        self.study_map.drag = Drag::Card(id, so_far + by);
    }

    /// What is dragged is drawn, and done when it is let go.
    fn drag_on_map(
        &mut self,
        ui: &mut egui::Ui,
        read: &Read,
        boxes: &BTreeMap<BoxId, Rect>,
        asked: &mut Vec<Asked>,
    ) {
        if self.study_map.drag == Drag::None {
            return;
        }
        let (pointer, down, now) =
            ui.input(|i| (i.pointer.latest_pos(), i.pointer.primary_down(), i.time));
        let Some(p) = pointer else { return };
        if !down {
            let drag = std::mem::take(&mut self.study_map.drag);
            self.dropped(drag, p, read, boxes, now, asked);
            return;
        }
        let layer = egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("study_map_drag"));
        let painter = ui.ctx().layer_painter(layer);
        let colour = Ink::of(ui.visuals()).result;
        let lang = self.session.lang;
        let carried = match &self.study_map.drag {
            Drag::Wire { start, .. } => {
                let start = self.study_map.cam.to_screen(*start);
                paint_loose_wire(&painter, start, p, Stroke::new(2.5, colour));
                None
            }
            Drag::Kind(kind) => Some(kind.command()),
            Drag::Sources(_) => Some("map_source"),
            Drag::Card(..) | Drag::None => None,
        };
        if let Some(key) = carried {
            let font = FontId::proportional(14.0);
            let at = p + egui::vec2(14.0, 0.0);
            painter.text(at, Align2::LEFT_CENTER, tr(lang, key), font, colour);
        }
        // The study a drop would act on.
        let is_wire = matches!(self.study_map.drag, Drag::Wire { .. });
        let takes = |id: BoxId| !is_wire || self.takes_wire(id).is_some();
        let studies = read
            .map
            .cards
            .iter()
            .filter_map(|c| boxes.get(&c.id).map(|r| (c.id, r)));
        let onto = studies.filter(|(id, r)| r.contains(p) && takes(*id)).last();
        if let (Some((_, r)), false) = (onto, matches!(self.study_map.drag, Drag::Card(..))) {
            let stroke = Stroke::new(2.0, colour);
            painter.rect_stroke(*r, 6.0, stroke, egui::StrokeKind::Outside);
        }
        ui.ctx().request_repaint();
    }

    fn wire_menu(&mut self, canvas: &egui::Response, asked: &mut Vec<Asked>) {
        let cuts = &self.study_map.cuts;
        if cuts.is_empty() {
            return;
        }
        let lang = self.session.lang;
        let name = |id| self.card_name(id);
        canvas.context_menu(|ui| {
            for cut in cuts {
                // On a trunk it is said which branch goes.
                let text = match cuts.len() {
                    1 => tr(lang, "map_cut_wire").to_owned(),
                    _ => (tr(lang, "map_cut_branch"))
                        .replacen("{}", cut.name, 1)
                        .replacen("{}", &name(cut.to), 1),
                };
                if ui.button(text).clicked() {
                    asked.extend(cut.edit().map(Asked::Edit));
                    ui.close();
                }
                // It leaves the source it has in common with others.
                let own = match cut.what {
                    Carried::Base(what) if what != Shared::Geometry => what,
                    _ => continue,
                };
                if cuts.len() == 1 && ui.button(tr(lang, "map_own_copy")).clicked() {
                    let to = cut.to;
                    asked.push(Asked::Edit(MapEdit::Own { what: own, to }));
                    ui.close();
                }
            }
        });
    }

    fn card_name(&self, id: ItemId) -> String {
        let study = self.session.cx.doc.analysis().and_then(|a| a.study(id));
        study.map_or_else(String::new, |s| s.name.clone())
    }

    fn map_keys(&mut self, ui: &egui::Ui, map: &StudyMap, asked: &mut Vec<Asked>) {
        let typing = ui.ctx().egui_wants_keyboard_input() || self.session.active_id().is_some();
        if typing {
            return;
        }
        let (delete, home, enter) = ui.input(|i| {
            (
                i.key_pressed(Key::Delete),
                i.key_pressed(Key::Home),
                i.key_pressed(Key::Enter),
            )
        });
        self.study_map.fit_asked |= home;
        let card = |id: BoxId| map.sources.iter().find(|s| source_key(s) == id);
        match self.study_map.chosen {
            Some(Chosen::Wire { from, to, what }) if delete => {
                asked.extend(cut(from, to, what).map(Asked::Edit));
                self.study_map.chosen = None;
            }
            Some(Chosen::Card(id)) if delete => {
                let edit = card(id).map(source::removal);
                asked.push(Asked::Edit(edit.unwrap_or(MapEdit::Remove(id))));
            }
            Some(Chosen::Card(id)) if enter && card(id).is_none() => asked.push(Asked::Open(id)),
            _ => {}
        }
    }

    /// Which of several things goes where a wire was dropped or an input was
    /// clicked.
    fn map_choice(&mut self, ui: &egui::Ui, asked: &mut Vec<Asked>) {
        let Some((choices, at)) = &self.study_map.choice else {
            return;
        };
        let mut chosen = None;
        let area = egui::Area::new(egui::Id::unique("study_map_choice"))
            .order(egui::Order::Foreground)
            .fixed_pos(*at)
            .show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    for (what, name) in choices {
                        if ui.button(name).clicked() {
                            chosen = Some(what.clone());
                        }
                    }
                });
            });
        let away = area.response.clicked_elsewhere();
        if chosen.is_some() || away {
            asked.extend(chosen);
            self.study_map.choice = None;
        }
    }

    /// Why something could not be done.
    fn map_message(&mut self, ui: &egui::Ui, rect: Rect) {
        let now = ui.input(|i| i.time);
        let shown = self.study_map.message.as_ref();
        let Some((text, _)) = shown.filter(|m| now - m.1 < MESSAGE_SECONDS) else {
            self.study_map.message = None;
            return;
        };
        let painter = ui.painter().with_clip_rect(rect);
        let font = FontId::proportional(14.0);
        let colour = ui.visuals().error_fg_color;
        let galley = painter.layout(text.clone(), font, colour, rect.width() * 0.7);
        let at = rect.center_bottom() - egui::vec2(galley.size().x * 0.5, galley.size().y + 20.0);
        let behind = Rect::from_min_size(at, galley.size()).expand(8.0);
        painter.rect_filled(behind, 6.0, ui.visuals().window_fill);
        painter.galley(at, galley, colour);
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs(1));
    }
}
