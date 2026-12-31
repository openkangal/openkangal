// SPDX-License-Identifier: AGPL-3.0-or-later
//! A study on the map: its steps with their states, what stands in the way
//! or what came out, and its buttons.

use super::drop::is_open;
use super::layout::{is_done, picture_height, BUTTONS, HEADER, LINE, PAD, REASON_LINES, ROW};
use super::wires::{Ink, Output};
use super::{Asked, Chosen, Drag, Read};
use crate::app::App;
use crate::icons;
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Rect, Sense, Stroke, StrokeKind};
use kangal_core::analysis::ItemId;
use kangal_core::i18n::tr;
use kangal_core::study_map::{Card, MapEdit, Step, StepRow, StepState, Wired, PICTURE_SIZE};

const MISSING: Color32 = Color32::from_rgb(230, 80, 70);
const CHANGED: Color32 = Color32::from_rgb(235, 170, 50);
const READY: Color32 = Color32::from_rgb(80, 160, 240);
const DONE: Color32 = Color32::from_rgb(90, 185, 100);
const CORNER: f32 = 6.0;
/// Below this zoom small text is only noise.
const READABLE: f32 = 0.45;

/// Can a wire be drawn from this step?
fn gives(step: Step) -> bool {
    step == Step::Results
}

fn colour(state: StepState, visuals: &egui::Visuals) -> Color32 {
    let own = match state {
        StepState::Missing | StepState::Failed => MISSING,
        StepState::OutOfDate => CHANGED,
        StepState::Ready => READY,
        StepState::Done => DONE,
        StepState::Later | StepState::Waiting => return visuals.weak_text_color(),
    };
    crate::ink::line(own, visuals)
}

/// The mark of a state: its colour alone would not do for everyone.
fn paint_state(painter: &egui::Painter, at: egui::Pos2, r: f32, state: StepState, c: Color32) {
    let line = Stroke::new((r * 0.45).max(1.0), c);
    match state {
        StepState::Done => {
            let points = [vec2(-r, 0.0), vec2(-0.25 * r, 0.75 * r), vec2(r, -0.75 * r)];
            painter.line(points.map(|p| at + p).to_vec(), line);
        }
        StepState::Failed => {
            let d = vec2(0.7 * r, 0.7 * r);
            painter.line_segment([at - d, at + d], line);
            painter.line_segment([at + vec2(-d.x, d.y), at + vec2(d.x, -d.y)], line);
        }
        StepState::Missing => {
            painter.line_segment([at - vec2(0.0, r), at + vec2(0.0, 0.25 * r)], line);
            painter.circle_filled(at + vec2(0.0, 0.85 * r), r * 0.28, c);
        }
        StepState::Ready | StepState::OutOfDate => {
            painter.circle_filled(at, r * 0.65, c);
        }
        StepState::Later | StepState::Waiting => {
            painter.circle_stroke(at, r * 0.65, Stroke::new(1.0, c));
        }
    }
}

/// `text` on one line of `width`, cut at its end.
pub(super) fn short(
    ui: &egui::Ui,
    text: &str,
    font: FontId,
    colour: Color32,
    width: f32,
    rows: usize,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::single_section(
        text.to_owned(),
        egui::TextFormat::simple(font, colour),
    );
    job.wrap.max_width = width;
    job.wrap.max_rows = rows;
    ui.painter().layout_job(job)
}

/// The parts of a card on screen while it is drawn from the top down.
struct Drawing<'a> {
    card: &'a Card,
    rect: Rect,
    zoom: f32,
    y: f32,
}

impl Drawing<'_> {
    /// The next strip of `height` units.
    fn next(&mut self, height: f32) -> Rect {
        let top = self.y;
        self.y += height * self.zoom;
        Rect::from_x_y_ranges(self.rect.x_range(), top..=self.y)
    }

    fn font(&self, size: f32) -> FontId {
        FontId::proportional(size * self.zoom)
    }

    fn id(&self, what: impl std::hash::Hash + std::fmt::Debug) -> egui::Id {
        egui::Id::unique(("study_card", self.card.id, what))
    }

    fn is_readable(&self) -> bool {
        self.zoom >= READABLE
    }
}

impl App {
    pub(super) fn show_card(
        &mut self,
        ui: &mut egui::Ui,
        read: &Read,
        card: &Card,
        rect: Rect,
        asked: &mut Vec<Asked>,
    ) {
        let zoom = self.study_map.cam.zoom;
        let visuals = ui.visuals().clone();
        let chosen = self.study_map.chosen == Some(Chosen::Card(card.id));
        let edge = match chosen {
            true => Stroke::new(2.0, visuals.selection.stroke.color),
            false => visuals.window_stroke,
        };
        let corner = CORNER * zoom;
        // Below its rows: a click anywhere takes the card.
        let own = egui::Id::unique(("study_card", card.id));
        let whole = ui.interact(rect, own, Sense::click_and_drag());
        ui.painter().rect_filled(rect, corner, visuals.window_fill);
        let mut d = Drawing {
            card,
            rect,
            zoom,
            y: rect.top(),
        };
        self.card_header(ui, &mut d);
        for step in &card.steps {
            self.card_step(ui, &mut d, step, asked);
        }
        if is_done(card) {
            self.card_result(ui, &mut d, read);
        } else if let Some((step, reason)) = &card.reason {
            self.card_reason(ui, &mut d, *step, reason, asked);
        }
        self.card_buttons(ui, &mut d, asked);
        ui.painter()
            .rect_stroke(rect, corner, edge, StrokeKind::Outside);
        self.card_events(card, &whole, asked);
    }

    fn card_events(&mut self, card: &Card, whole: &egui::Response, asked: &mut Vec<Asked>) {
        whole.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &card.name));
        if whole.double_clicked() {
            asked.push(Asked::Open(card.id));
        } else if whole.clicked() || whole.secondary_clicked() || whole.drag_started() {
            self.study_map.chosen = Some(Chosen::Card(card.id));
            if self.session.active_id().is_none() {
                asked.push(Asked::Choose(card.id));
            }
        }
        if whole.dragged_by(egui::PointerButton::Primary) {
            self.drag_card(card.id, whole.drag_delta());
        }
        let lang = self.session.lang;
        whole.context_menu(|ui| {
            let entries = [
                ("map_open", Asked::Open(card.id)),
                ("map_settings", Asked::Settings(card.id)),
                ("map_compute", Asked::Compute(Some(card.id))),
                ("map_remove", Asked::Edit(MapEdit::Remove(card.id))),
            ];
            for (key, what) in entries {
                let enabled = key != "map_compute" || card.computable;
                if ui
                    .add_enabled(enabled, egui::Button::new(tr(lang, key)))
                    .clicked()
                {
                    asked.push(what);
                    ui.close();
                }
            }
        });
    }

    fn card_header(&self, ui: &egui::Ui, d: &mut Drawing) {
        let strip = d.next(HEADER);
        let visuals = ui.visuals();
        let round = (CORNER * d.zoom) as u8;
        let top = egui::CornerRadius {
            nw: round,
            ne: round,
            sw: 0,
            se: 0,
        };
        let fill = visuals.widgets.inactive.weak_bg_fill;
        ui.painter().rect_filled(strip, top, fill);
        let size = 20.0 * d.zoom;
        let centre = strip.left_center() + vec2(PAD * d.zoom + size * 0.5, 0.0);
        let icon = Rect::from_center_size(centre, vec2(size, size));
        let text = visuals.strong_text_color();
        icons::paint(d.card.icon, ui.painter(), icon, text, true);
        let left = icon.right() + PAD * d.zoom;
        let font = d.font(15.0);
        let name = short(ui, &d.card.name, font, text, strip.right() - left - 4.0, 1);
        let at = pos2(left, strip.center().y - name.size().y * 0.5);
        ui.painter().galley(at, name, text);
    }

    fn card_step(
        &mut self,
        ui: &mut egui::Ui,
        d: &mut Drawing,
        row: &StepRow,
        asked: &mut Vec<Asked>,
    ) {
        let strip = d.next(ROW);
        let visuals = ui.visuals().clone();
        let resp = ui.interact(
            strip.shrink2(vec2(1.0, 0.0)),
            d.id(row.step as u8),
            Sense::click_and_drag(),
        );
        let label = format!("{} {}", d.card.name, row.name);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
        if resp.hovered() {
            let fill = visuals.widgets.hovered.weak_bg_fill;
            ui.painter().rect_filled(strip, 0.0, fill);
        }
        let weak = visuals.weak_text_color();
        let own = colour(row.state, &visuals);
        let mark = strip.left_center() + vec2((PAD + 6.0) * d.zoom, 0.0);
        paint_state(ui.painter(), mark, 5.0 * d.zoom, row.state, own);
        if d.is_readable() {
            let left = strip.left() + (PAD + 18.0) * d.zoom;
            let right = strip.right() - PAD * d.zoom;
            let names = ui.painter().text(
                pos2(left, strip.center().y),
                Align2::LEFT_CENTER,
                row.name,
                d.font(13.0),
                visuals.text_color(),
            );
            let room = right - names.right() - PAD * d.zoom;
            let text = short(
                ui,
                &self.session.said(&row.text),
                d.font(13.0),
                weak,
                room.max(0.0),
                1,
            );
            let at = pos2(
                right - text.size().x,
                strip.center().y - text.size().y * 0.5,
            );
            ui.painter().galley(at, text, weak);
        }
        if gives(row.step) {
            let at = strip.right_center();
            ui.painter().circle_filled(at, 3.5 * d.zoom, own);
        }
        self.input_dot(ui, d, row, strip);
        if resp.drag_started() {
            self.study_map.drag = match gives(row.step) {
                true => Drag::Wire {
                    from: Output::Result(d.card.id),
                    start: self.study_map.cam.to_graph(strip.right_center()),
                },
                false => Drag::Card(d.card.id, egui::Vec2::ZERO),
            };
        }
        if let (Drag::Card(id, by), true) = (&mut self.study_map.drag, resp.dragged()) {
            if *id == d.card.id {
                *by += resp.drag_delta() / d.zoom;
            }
        }
        if resp.double_clicked() {
            asked.push(Asked::Open(d.card.id));
        } else if resp.clicked() {
            asked.push(match is_open(row.input) {
                true => Asked::Offer(d.card.id, row.step, strip.left_bottom()),
                false => Asked::Step(d.card.id, row.step),
            });
        }
        if is_open(row.input) {
            let text = tr(self.session.lang, "map_connect").replace("{}", row.name);
            resp.on_hover_text(text);
        } else if let Some(note) = &row.note {
            resp.on_hover_text(self.session.said(note));
        }
    }

    /// The dot where a wire goes in: a ring while there is none. One that
    /// takes the wire being drawn lights up.
    fn input_dot(&self, ui: &egui::Ui, d: &Drawing, row: &StepRow, strip: Rect) {
        let Some(input) = row.input else { return };
        let visuals = ui.visuals();
        let at = strip.left_center();
        let painter = ui.painter();
        if self.takes_wire(d.card.id) == Some(row.step) {
            let lit = Ink::of(visuals).result;
            painter.circle_filled(at, 8.0 * d.zoom, lit.gamma_multiply(0.35));
            painter.circle_filled(at, 4.5 * d.zoom, lit);
            return;
        }
        let weak = visuals.weak_text_color();
        let ring = match input {
            Wired::Connected => {
                painter.circle_filled(at, 3.5 * d.zoom, weak);
                return;
            }
            Wired::Open => colour(StepState::Missing, visuals),
            Wired::Free => weak,
        };
        painter.circle_filled(at, 4.0 * d.zoom, visuals.window_fill);
        painter.circle_stroke(at, 4.0 * d.zoom, Stroke::new(1.5 * d.zoom, ring));
    }

    /// Why it cannot be computed; a click leads to the place that mends it.
    fn card_reason(
        &self,
        ui: &mut egui::Ui,
        d: &mut Drawing,
        step: Step,
        reason: &str,
        asked: &mut Vec<Asked>,
    ) {
        let strip = d
            .next(LINE * REASON_LINES as f32)
            .shrink2(vec2(PAD * d.zoom, 0.0));
        // Only what has to be mended is red.
        let state = d.card.steps.iter().find(|s| s.step == step);
        let own = match state.map(|s| s.state) {
            Some(StepState::Waiting) => ui.visuals().weak_text_color(),
            _ => crate::ink::text(MISSING, ui.visuals()),
        };
        let resp = ui.interact(strip, d.id("reason"), Sense::click());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Link, true, reason));
        if d.is_readable() {
            let text = short(
                ui,
                &self.session.said(reason),
                d.font(12.0),
                own,
                strip.width(),
                REASON_LINES,
            );
            if resp.hovered() {
                let y = strip.top() + text.size().y;
                let line = [pos2(strip.left(), y), pos2(strip.left() + text.size().x, y)];
                ui.painter().line_segment(line, Stroke::new(1.0, own));
            }
            ui.painter().galley(strip.min, text, own);
        }
        if resp.clicked() {
            let row = d.card.steps.iter().find(|s| s.step == step);
            asked.push(match row.is_some_and(|r| is_open(r.input)) {
                true => Asked::Offer(d.card.id, step, strip.left_bottom()),
                false => Asked::Step(d.card.id, step),
            });
        }
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(self.session.said(reason));
    }

    fn card_result(&mut self, ui: &egui::Ui, d: &mut Drawing, read: &Read) {
        let strip = d.next(picture_height() + PAD);
        let picture = strip.shrink2(vec2(PAD * d.zoom, PAD * 0.5 * d.zoom));
        if let Some(texture) = self.card_texture(ui.ctx(), d.card.id, read) {
            let all = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            ui.painter().image(texture, picture, all, Color32::WHITE);
        }
        for figure in &d.card.figures {
            let line = d.next(LINE);
            if d.is_readable() {
                let colour = ui.visuals().text_color();
                let room = line.width() - 2.0 * PAD * d.zoom;
                let text = short(
                    ui,
                    &self.session.said(figure),
                    d.font(12.0),
                    colour,
                    room,
                    1,
                );
                let at = line.min + vec2(PAD * d.zoom, 0.0);
                ui.painter().galley(at, text, colour);
            }
        }
    }

    /// The picture of study `id`; made once for each state of the map.
    fn card_texture(
        &mut self,
        ctx: &egui::Context,
        id: ItemId,
        read: &Read,
    ) -> Option<egui::TextureId> {
        let load = |p: kangal_core::study_map::CardPicture| {
            let image = egui::ColorImage::from_rgba_unmultiplied(PICTURE_SIZE, &p.rgba);
            ctx.load_texture("study_card", image, Default::default())
        };
        let session = &self.session;
        let make = || session.card_picture(id).map(load);
        self.study_map.pictures.of(id, &read.key, make)
    }

    fn card_buttons(&self, ui: &mut egui::Ui, d: &mut Drawing, asked: &mut Vec<Asked>) {
        d.next(PAD * 0.5);
        let strip = d.next(BUTTONS).shrink2(vec2(PAD * d.zoom, 3.0 * d.zoom));
        let lang = self.session.lang;
        let middle = strip.center().x;
        let gap = PAD * 0.5 * d.zoom;
        let both = [
            (
                "map_open",
                strip.left()..=middle - gap,
                true,
                Asked::Open(d.card.id),
            ),
            (
                "map_compute",
                middle + gap..=strip.right(),
                d.card.computable,
                Asked::Compute(Some(d.card.id)),
            ),
        ];
        for (key, x, enabled, what) in both {
            let place = Rect::from_x_y_ranges(x, strip.y_range());
            let text = tr(lang, key);
            let sense = if enabled {
                Sense::click()
            } else {
                Sense::hover()
            };
            let resp = ui.interact(place, d.id(key), sense);
            let label = format!("{} {text}", d.card.name);
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, &label));
            let look = match enabled {
                true => *ui.style().interact(&resp),
                false => ui.visuals().widgets.noninteractive,
            };
            ui.painter()
                .rect_filled(place, 4.0 * d.zoom, look.weak_bg_fill);
            let colour = match enabled {
                true => look.text_color(),
                false => {
                    let weak = ui.visuals().weak_text_color();
                    weak.gamma_multiply(if ui.visuals().dark_mode { 0.6 } else { 0.8 })
                }
            };
            let centre = Align2::CENTER_CENTER;
            ui.painter()
                .text(place.center(), centre, text, d.font(13.0), colour);
            if resp.clicked() {
                asked.push(what);
            }
        }
    }
}
