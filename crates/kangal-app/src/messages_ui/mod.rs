// SPDX-License-Identifier: AGPL-3.0-or-later
//! The messages in the window (docs/design/messages.md): the bell at the right end of
//! the menus, the panel below it, and what floats over the view for some seconds. The
//! list itself is the workspace's.

mod floats;
mod panel;

use super::App;
use eframe::egui::{self, pos2, vec2, Color32, Rect, RichText, Stroke};
use floats::Floats;
use kangal_core::i18n::tr;
use kangal_core::messages::{Kind, Message};
use kangal_core::session::Session;
use std::time::Duration;

/// Of the panel and of what floats.
const WIDTH: f32 = 420.0;
/// What was typed is over so many seconds after the last key: a message about half a
/// number is none.
const TYPED: f64 = 0.7;

#[derive(Default)]
pub(super) struct Desk {
    floats: Floats,
    /// The kind the panel shows; none: all.
    filter: Option<Kind>,
    /// Where the bell is.
    bell: Option<Rect>,
    /// When a key was pressed last.
    typed: Option<f64>,
}

impl App {
    /// Once a frame, when all of the frame's events are done.
    pub(super) fn message_work(&mut self, ctx: &egui::Context) {
        let settled = self.has_settled(ctx);
        if settled {
            self.session.follow_messages();
        }
        // Nothing of it stands in a picture.
        if self.picture.is_some() {
            return;
        }
        if self.session.notices_open() {
            self.session.messages_mut().mark_read();
        }
        self.message_floats(ctx);
        self.message_panel(ctx);
        // The session keeps a notice until it is dismissed, for agents. Here it is
        // read once it no longer stands over the view; the list has it.
        if settled && self.session.notice.is_some() && !self.messages.floats.has_message() {
            self.session.dismiss_notice();
        }
    }

    /// Is nothing being dragged or typed?
    fn has_settled(&mut self, ctx: &egui::Context) -> bool {
        let (now, dragged, typed) = ctx.input(|i| {
            let key = |e: &egui::Event| {
                matches!(
                    e,
                    egui::Event::Text(_) | egui::Event::Key { pressed: true, .. }
                )
            };
            (i.time, i.pointer.any_down(), i.events.iter().any(key))
        });
        if typed {
            self.messages.typed = Some(now);
        }
        let settled = self.messages.typed.is_none_or(|t| now - t >= TYPED);
        if !settled {
            ctx.request_repaint_after(Duration::from_secs_f64(TYPED));
        }
        settled && !dragged
    }

    /// The bell, with the number of what is not read or answered yet in the colour of
    /// the worst.
    pub(super) fn message_bell(&mut self, ui: &mut egui::Ui) {
        let lang = self.session.lang;
        let messages = self.session.messages();
        let unread = messages.unread() + self.session.unread_notices();
        let colour = messages.worst().map(|kind| colour(ui, kind));
        let bell = bell(ui, tr(lang, "msg_title"), unread > 0, colour);
        self.messages.bell = Some(bell.rect);
        if unread > 0 {
            let number = RichText::new(unread.to_string()).strong();
            ui.label(match colour {
                Some(colour) => number.color(colour),
                None => number,
            });
        }
        let hover = match self.session.newer_version() {
            Some(newer) => tr(lang, "nt_newer").replacen("{}", &newer.name, 1),
            None => tr(lang, "msg_title").to_owned(),
        };
        if bell.on_hover_text(hover).clicked() {
            match self.session.notices_open() {
                true => self.session.close_notices(),
                false => self.session.open_notices(),
            }
        }
    }
}

fn colour(ui: &egui::Ui, kind: Kind) -> Color32 {
    let dark = ui.visuals().dark_mode;
    match kind {
        Kind::Error => crate::tree_icons::failed_text(dark),
        Kind::Warning => crate::tree_icons::warned_text(dark),
        Kind::Done => crate::tree_icons::done_text(dark),
        Kind::News => ui.visuals().text_color(),
    }
}

/// The text of `message` as it is shown. The colour is not all that tells its kind;
/// an error says itself that something was not done.
fn shown(message: &Message, s: &Session) -> String {
    let form = match message.kind {
        Kind::Warning => "msg_a_warning",
        Kind::Done => "msg_a_done",
        Kind::Error | Kind::News => return s.said(&message.text),
    };
    tr(s.lang, form).replacen("{}", &s.said(&message.text), 1)
}

/// A button with a bell on it, filled while something is unread.
fn bell(ui: &mut egui::Ui, name: &str, unread: bool, colour: Option<Color32>) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(20.0, 18.0), egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    let own = ui.style().interact(&response).fg_stroke.color;
    let colour = colour.unwrap_or(own);
    let c = rect.center();
    let at = |x: f32, y: f32| pos2(c.x + x, c.y + y);
    let body = vec![
        at(-6.0, 4.0),
        at(-4.0, 2.0),
        at(-4.0, -2.0),
        at(-2.0, -5.5),
        at(2.0, -5.5),
        at(4.0, -2.0),
        at(4.0, 2.0),
        at(6.0, 4.0),
    ];
    let line = Stroke::new(1.3, colour);
    let painter = ui.painter();
    if unread {
        let middle = Rect::from_min_max(at(-4.0, -4.0), at(4.0, 4.0));
        painter.rect_filled(middle, 3.0, colour);
    }
    painter.add(egui::Shape::closed_line(body, line));
    painter.line_segment([at(-1.5, 6.5), at(1.5, 6.5)], line);
    response
}
