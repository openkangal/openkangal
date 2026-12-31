// SPDX-License-Identifier: AGPL-3.0-or-later
//! The arrows of the running command that pull a value (docs/design/grips.md):
//! drawn, picked and reported. What they mean, and the value a place of the
//! cursor gives, is the session's (`Session::grips`).

use super::*;
use kangal_core::grip::{Pointer, Way};
use kangal_core::session::ShownGrip;

/// How near the cursor must come to an arrow, in points of the screen.
const REACH: f32 = 10.0;
/// The length of an arrow, and of its head.
const ARROW: f32 = 34.0;
const HEAD: f32 = 10.0;
/// How far an arrow that turns something round stands beside its place.
const ASIDE: f32 = 18.0;
/// The arrow of a formula's value.
const DRIVEN: Color32 = Color32::from_gray(140);

/// What the view remembers of the arrows between frames.
#[derive(Default)]
pub(super) struct Grips {
    /// The arrows as of a state of the session: asking for them takes the
    /// profile of the feature.
    shown: Option<(u64, Vec<ShownGrip>)>,
    /// The row whose arrow is dragged, and where it was pressed.
    held: Option<(&'static str, Pos2)>,
    /// The box at an arrow a value is typed into.
    entry: Option<Entry>,
    /// A click would go to an edge under the arrow the cursor is on.
    yields: bool,
}

struct Entry {
    field: &'static str,
    text: String,
    /// The value of the row, shown until something is typed.
    now: String,
    at: Pos2,
    /// It takes the keyboard when it is drawn first.
    fresh: bool,
    refused: Option<String>,
}

/// An arrow on the screen.
struct Drawn {
    from: Pos2,
    to: Pos2,
    /// How square to the view it is: 1 across it, 0 along it.
    across: f64,
}

impl Viewport {
    /// The millimetres a pixel is at `p`.
    fn pixel_at(&self, center: Pos2, p: DVec3) -> f64 {
        let (_, z) = self.cam.project(center, p);
        1.0 / (self.cam.scale * self.cam.magnification(z))
    }

    fn arrow(&self, center: Pos2, g: &ShownGrip) -> Drawn {
        let head = g.grip.head(g.value);
        let way = g.grip.heading(g.value) * g.grip.per.signum();
        let (from, _) = self.cam.project(center, head);
        let mm = self.pixel_at(center, head);
        let (tip, _) = self
            .cam
            .project(center, head + way * (f64::from(ARROW) * mm));
        let d = tip - from;
        let across = f64::from(d.length() / ARROW).min(1.0);
        // Along the view the arrow points up, the way it is then dragged.
        let d = match d.length() > 4.0 {
            true => d.normalized() * ARROW,
            false => egui::vec2(0.0, -ARROW),
        };
        let aside = match g.grip.way {
            Way::Flip { .. } => egui::vec2(-d.y, d.x) / ARROW * ASIDE,
            _ => egui::Vec2::ZERO,
        };
        Drawn {
            from: from + aside,
            to: from + aside + d,
            across,
        }
    }

    /// The arrow under the cursor: the nearest, and of two as near the one
    /// that is more square to the view.
    fn grip_at(&self, center: Pos2, list: &[ShownGrip], pos: Pos2) -> Option<usize> {
        let near = |a: &(usize, f32, f64), b: &(usize, f32, f64)| match (a.1 - b.1).abs() < 2.0 {
            true => b.2.total_cmp(&a.2),
            false => a.1.total_cmp(&b.1),
        };
        list.iter()
            .enumerate()
            .map(|(i, g)| {
                let d = self.arrow(center, g);
                (i, dist_to_segment(pos, d.from, d.to), d.across)
            })
            .filter(|(_, d, _)| *d <= REACH)
            .min_by(near)
            .map(|(i, ..)| i)
    }

    /// Is an edge or a vertex under the cursor that the running command waits
    /// for?
    ///
    /// A click on it goes to the command and not to the arrow drawn over it:
    /// the arrow of a round stands at the first edge picked, where the next
    /// edge is often close by. Pulling still takes the arrow, and a face is
    /// wide enough to be clicked beside it.
    fn wants_what_is_under(&self, session: &Session, center: Pos2, pos: Pos2) -> bool {
        if session.request().pick.is_none() {
            return false;
        }
        match self.pick(session, center, pos) {
            Some(Pick::Sub(feature, sub @ (SubRef::Edge(_) | SubRef::Vertex(_)))) => {
                (session.sub_item(feature, sub)).is_some_and(|item| session.prefers(&item))
            }
            _ => false,
        }
    }

    fn pointer(&self, center: Pos2, g: &ShownGrip, press: Pos2, pos: Pos2, fine: bool) -> Pointer {
        Pointer {
            ray: self.cam.ray(center, pos),
            perspective: self.cam.perspective,
            pixel: self.pixel_at(center, g.grip.head(g.value)),
            up: f64::from(press.y - pos.y),
            fine,
        }
    }

    /// Presses, drags and clicks on the arrows. True while the cursor is
    /// theirs, so nothing under them is highlighted or picked. `free`: nothing
    /// else drawn over the model has the cursor.
    pub(super) fn grip_input(
        &mut self,
        ui: &egui::Ui,
        session: &mut Session,
        center: Pos2,
        resp: &egui::Response,
        free: bool,
    ) -> bool {
        if session.active_id().is_none() {
            self.grips = Grips::default();
            return false;
        }
        let now = session.generation;
        if self.grips.shown.as_ref().is_none_or(|s| s.0 != now) {
            self.grips.shown = Some((now, session.grips()));
        }
        self.grips.yields = false;
        let list = self.grips.shown.as_ref().map_or(&[][..], |s| &s.1[..]);
        let (press, latest, fine) = ui.input(|i| {
            (
                i.pointer.press_origin(),
                i.pointer.latest_pos(),
                i.modifiers.shift,
            )
        });
        if let Some((field, from)) = self.grips.held {
            let held = list.iter().find(|g| g.grip.field == field);
            if let (Some(g), Some(pos)) = (held, latest) {
                let at = self.pointer(center, g, from, pos, fine);
                session.grip_move(&at);
            }
            if resp.drag_stopped() || self.navigating {
                self.grips.held = None;
                session.grip_end();
            }
            ui.ctx().request_repaint();
            return true;
        }
        if !free || self.navigating {
            return false;
        }
        let hover = resp.hover_pos();
        let over = hover.and_then(|p| self.grip_at(center, list, p));
        // The press decides, not where the cursor is once egui calls it a drag.
        if resp.drag_started_by(egui::PointerButton::Primary) {
            let grabbed = press.and_then(|p| Some((self.grip_at(center, list, p)?, p)));
            if let Some((i, from)) = grabbed {
                let g = &list[i];
                let field = g.grip.field;
                let at = self.pointer(center, g, from, from, fine);
                self.grips.entry = None;
                if session.grip_start(field, &at) {
                    self.grips.held = Some((field, from));
                }
                return true;
            }
        }
        let Some(i) = over else {
            return false;
        };
        // An arrow that turns something round is there to be clicked only.
        let turns = matches!(list[i].grip.way, Way::Flip { .. });
        if !turns && hover.is_some_and(|p| self.wants_what_is_under(session, center, p)) {
            self.grips.yields = true;
            return false;
        }
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
        if resp.clicked() {
            let g = &list[i];
            let field = g.grip.field;
            if matches!(g.grip.way, Way::Flip { .. }) {
                session.click_grip(field);
            } else if !g.driven {
                let at = self.arrow(center, g).to;
                self.grips.entry = Some(Entry::new(field, "", g.text.clone(), at));
            }
        }
        true
    }

    /// Esc ends a drag of an arrow or closes the box at it, and nothing else.
    pub(crate) fn grip_takes_esc(&mut self, session: &mut Session) -> bool {
        let entry = self.grips.entry.take().is_some();
        let held = self.grips.held.take().is_some();
        if held {
            session.grip_cancel();
        }
        entry || held
    }

    /// A number typed while an arrow is dragged goes into the box at it; the
    /// drag is over and the value is that of the press until Enter.
    pub(crate) fn grip_takes_typing(&mut self, session: &mut Session, typed: &str) -> bool {
        let Some((field, from)) = self.grips.held.take() else {
            return false;
        };
        session.grip_cancel();
        self.grips.entry = Some(Entry::new(field, typed, String::new(), from));
        true
    }

    /// Is a value being typed at an arrow? Enter is then the box's.
    pub(crate) fn grip_entry_open(&self) -> bool {
        self.grips.entry.is_some()
    }

    /// The box at an arrow: Enter gives the row what was typed, a value with
    /// or without a unit or a formula, as its cell in the dialog does.
    pub(super) fn grip_entry(&mut self, ui: &egui::Ui, session: &mut Session) {
        let Some(mut entry) = self.grips.entry.take() else {
            return;
        };
        if session.active_id().is_none() {
            return;
        }
        let area = egui::Area::new(egui::Id::unique("grip_entry"))
            .order(egui::Order::Foreground)
            .fixed_pos(entry.at + egui::vec2(10.0, -12.0));
        let left = area
            .show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style())
                    .show(ui, |ui| {
                        let edit = egui::TextEdit::singleline(&mut entry.text)
                            .hint_text(entry.now.as_str())
                            .desired_width(90.0);
                        let resp = ui.add(edit);
                        if let Some(why) = &entry.refused {
                            ui.colored_label(ui.visuals().error_fg_color, why);
                        }
                        if std::mem::take(&mut entry.fresh) {
                            resp.request_focus();
                        }
                        resp.lost_focus()
                    })
                    .inner
            })
            .inner;
        if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            if entry.text.trim().is_empty() {
                return;
            }
            match session.set_field_formula(entry.field, &entry.text) {
                Ok(()) => return,
                Err(e) => {
                    entry.refused = Some(e.text(session.lang));
                    entry.fresh = true;
                }
            }
        } else if left {
            return;
        }
        self.grips.entry = Some(entry);
    }

    pub(super) fn paint_grips(
        &self,
        painter: &egui::Painter,
        session: &Session,
        center: Pos2,
        hover: Option<Pos2>,
    ) {
        let list = self.grips.shown.as_ref().map_or(&[][..], |s| &s.1[..]);
        if session.active_id().is_none() {
            return;
        }
        let held = self.grips.held.map(|h| h.0);
        let over = hover
            .filter(|_| held.is_none() && !self.grips.yields)
            .and_then(|p| self.grip_at(center, list, p));
        for (i, g) in list.iter().enumerate() {
            let lit = held == Some(g.grip.field) || over == Some(i);
            let ink = match (g.driven, lit) {
                (true, _) => DRIVEN,
                (_, true) => selected_ink(session),
                _ => palette(session).measure,
            };
            let thin = Stroke::new(1.0, ink.gamma_multiply(0.7));
            for w in self.trail(center, g).windows(2) {
                painter.line_segment([w[0], w[1]], thin);
            }
            let d = self.arrow(center, g);
            let way = (d.to - d.from).normalized();
            let side = egui::vec2(-way.y, way.x) * (HEAD * 0.45);
            let heads = match g.grip.way {
                Way::Flip { .. } => vec![(d.to, way), (d.from, -way)],
                _ => vec![(d.to, way)],
            };
            painter.line_segment(
                [d.from, d.to],
                Stroke::new(if lit { 3.0 } else { 2.0 }, ink),
            );
            for (tip, way) in heads {
                let base = tip - way * HEAD;
                let points = vec![tip, base + side, base - side];
                painter.add(Shape::convex_polygon(points, ink, Stroke::NONE));
            }
            // The value stands at the arrow the cursor is on.
            if lit {
                let font = egui::FontId::proportional(13.0);
                let text = painter.layout_no_wrap(g.text.clone(), font, Color32::WHITE);
                let at = d.to + egui::vec2(10.0, -8.0);
                let plate = Rect::from_min_size(at, text.size()).expand(4.0);
                painter.rect_filled(plate, 3.0, Color32::from_black_alpha(190));
                painter.galley(at, text, Color32::WHITE);
            }
        }
    }

    /// The way from the value 0 to the arrow, on the screen.
    fn trail(&self, center: Pos2, g: &ShownGrip) -> Vec<Pos2> {
        let steps = match g.grip.way {
            Way::Line { .. } => 1,
            Way::Circle { .. } => {
                (g.value.to_degrees().abs() / 5.0).ceil().clamp(1.0, 144.0) as u32
            }
            Way::Flip { .. } => return Vec::new(),
        };
        (0..=steps)
            .map(|i| g.value * f64::from(i) / f64::from(steps))
            .map(|v| self.cam.project(center, g.grip.head(v)).0)
            .collect()
    }
}

impl Entry {
    fn new(field: &'static str, text: &str, now: String, at: Pos2) -> Entry {
        Entry {
            field,
            text: text.to_owned(),
            now,
            at,
            fresh: true,
            refused: None,
        }
    }
}
