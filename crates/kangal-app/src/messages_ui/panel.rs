// SPDX-License-Identifier: AGPL-3.0-or-later
//! The panel below the bell: what waits for the person on top (the question of the
//! first start, a newer version, answers and notices of the site), then the messages
//! of this run, the newest first.

use super::{colour, shown, App, WIDTH};
use eframe::egui::{self, vec2, RichText};
use kangal_core::i18n::{tr, Lang};
use kangal_core::messages::{Kind, Message};

const LIST_HEIGHT: f32 = 360.0;

enum Pressed {
    Filter(Option<Kind>),
    GoTo(u64),
    Remove(u64),
    Clear,
}

impl App {
    pub(super) fn message_panel(&mut self, ctx: &egui::Context) {
        if !self.session.notices_open() {
            return;
        }
        let lang = self.session.lang;
        let mut open = true;
        let mut pressed = None;
        let below = self.messages.bell.map(|b| b.right_bottom());
        let place = below.unwrap_or(ctx.content_rect().right_top()) + vec2(0.0, 6.0);
        egui::Window::new(tr(lang, "msg_title"))
            .id(egui::Id::NULL.with("messages"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .pivot(egui::Align2::RIGHT_TOP)
            .fixed_pos(place)
            .show(ctx, |ui| {
                ui.set_width(WIDTH);
                self.site_messages(ui, lang);
                pressed = self.message_list(ui, lang);
            });
        if !open {
            self.session.close_notices();
        }
        match pressed {
            Some(Pressed::Filter(kind)) => self.messages.filter = kind,
            Some(Pressed::GoTo(n)) => {
                self.session.go_to_message(n);
            }
            Some(Pressed::Remove(n)) => self.session.messages_mut().remove(n),
            Some(Pressed::Clear) => self.session.messages_mut().clear(),
            None => {}
        }
    }

    fn message_list(&self, ui: &mut egui::Ui, lang: Lang) -> Option<Pressed> {
        let messages = self.session.messages();
        if messages.iter().next().is_none() {
            if !self.site_has_messages() {
                ui.weak(tr(lang, "nt_none"));
            }
            return None;
        }
        let mut pressed = None;
        let filter = self.messages.filter;
        ui.horizontal(|ui| {
            let kinds = Kind::ALL.map(|kind| (Some(kind), kind.text()));
            for (kind, text) in [(None, "msg_all")].into_iter().chain(kinds) {
                if ui
                    .selectable_label(filter == kind, tr(lang, text))
                    .clicked()
                {
                    pressed = Some(Pressed::Filter(kind));
                }
            }
            if ui.button(tr(lang, "msg_clear")).clicked() {
                pressed = Some(Pressed::Clear);
            }
        });
        let now = kangal_core::platform::now_secs();
        egui::ScrollArea::vertical()
            .id_salt("messages")
            .max_height(LIST_HEIGHT)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                for message in messages.iter() {
                    if filter.is_some_and(|kind| kind != message.kind) {
                        continue;
                    }
                    let row = ui.push_id(message.number, |ui| {
                        self.message_row(ui, message, now, lang)
                    });
                    pressed = row.inner.or(pressed.take());
                }
            });
        pressed
    }

    fn message_row(
        &self,
        ui: &mut egui::Ui,
        message: &Message,
        now: Option<u64>,
        lang: Lang,
    ) -> Option<Pressed> {
        let mut pressed = None;
        let text = RichText::new(shown(message, &self.session)).color(colour(ui, message.kind));
        ui.add(egui::Label::new(text).wrap());
        ui.horizontal(|ui| {
            ui.weak(circumstances(message, now, lang));
            let there = self.session.can_go_to_message(message.number);
            if there && ui.small_button(tr(lang, "msg_go")).clicked() {
                pressed = Some(Pressed::GoTo(message.number));
            }
            if ui.small_button(tr(lang, "msg_copy")).clicked() {
                ui.ctx().copy_text(self.session.said(&message.text));
            }
            if ui.small_button(tr(lang, "msg_remove")).clicked() {
                pressed = Some(Pressed::Remove(message.number));
            }
        });
        ui.add_space(6.0);
        pressed
    }
}

/// When it was said, in which document and by which command, and how often.
fn circumstances(message: &Message, now: Option<u64>, lang: Lang) -> String {
    let mut parts = Vec::new();
    if let Some((now, at)) = now.zip(message.at) {
        parts.push(match now.saturating_sub(at) / 60 {
            0 => tr(lang, "msg_now").to_owned(),
            minutes => tr(lang, "msg_ago").replacen("{}", &minutes.to_string(), 1),
        });
    }
    if !message.source.name.is_empty() {
        parts.push(message.source.name.clone());
    }
    parts.extend(message.source.command.map(|id| tr(lang, id).to_owned()));
    if message.count > 1 {
        parts.push(tr(lang, "msg_times").replacen("{}", &message.count.to_string(), 1));
    }
    parts.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_core::messages::{Messages, Source};

    #[test]
    fn a_row_tells_when_where_and_how_often() {
        let mut list = Messages::default();
        let source = Source {
            document: Some(1),
            name: "Part1".into(),
            ..Source::default()
        };
        for _ in 0..2 {
            list.add(Kind::Error, "x", source.clone(), Some(1000), false);
        }
        let told = |now| circumstances(list.iter().next().unwrap(), now, Lang::En);
        assert_eq!(told(Some(1010)), "just now, Part1, 2 times");
        assert_eq!(told(Some(1300)), "5 min ago, Part1, 2 times");
        assert_eq!(told(None), "Part1, 2 times");
    }
}
