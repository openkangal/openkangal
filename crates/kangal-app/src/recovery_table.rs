// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the question after a crash shows (docs/design/recovery.md,
//! "Recovering"): the documents as a table, the records that cannot be opened
//! as a closed section below it, and the buttons. No row wraps: a text that
//! is too long loses its middle and is whole on hover.

use super::tree_room::cut;
use eframe::egui::{self, Align, Label, Layout, RichText, Sense, TextStyle, Ui};
use kangal_core::i18n::{tr, Lang};
use kangal_core::recovery::SharedKeeper;
use kangal_core::recovery_question::{Answer, Asked};

/// The width of the dialog, where the window has the room.
const WIDTH: f32 = 700.0;
/// The columns behind the name, which has the rest.
const KIND: f32 = 90.0;
const TIME: f32 = 110.0;
const UNSAVED: f32 = 130.0;
const SIZE: f32 = 70.0;
const REASON: f32 = 160.0;
const BUTTON: f32 = 76.0;
/// Kept free at the right for the scroll bar.
const BAR: f32 = 14.0;
/// The least room of a name.
const NAME: f32 = 80.0;

/// The dialog's content. The button pressed, if one was.
pub(super) fn show(
    ui: &mut Ui,
    lang: Lang,
    keeper: &SharedKeeper,
    asked: &[Asked],
) -> Option<Answer> {
    let window = ui.ctx().content_rect().size();
    ui.set_width(WIDTH.min(window.x - 60.0));
    ui.heading(tr(lang, "recovery_title"));
    if !asked.is_empty() {
        ui.label(tr(lang, "recovery_intro"));
        ui.add_space(6.0);
        head(ui, lang, keeper, asked);
        ui.separator();
    }
    // A long list scrolls: the buttons stay in the window.
    let height = (window.y - 240.0).max(120.0);
    egui::ScrollArea::vertical()
        .max_height(height)
        .show(ui, |ui| {
            for one in asked {
                document(ui, lang, keeper, one);
            }
            unreadable(ui, lang, keeper, asked.is_empty());
        });
    ui.separator();
    buttons(ui, lang, asked)
}

/// A cell `width` wide at the cursor of a row.
fn cell(ui: &mut Ui, width: f32, content: impl FnOnce(&mut Ui)) {
    let size = egui::vec2(width, ui.spacing().interact_size.y);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let place = egui::UiBuilder::new()
        .max_rect(rect)
        .layout(Layout::left_to_right(Align::Center));
    content(&mut ui.new_child(place));
}

/// `text` as it fits into `room`.
fn fitted(ui: &Ui, text: &str, style: &TextStyle, room: f32) -> String {
    let font = style.resolve(ui.style());
    let short = ui
        .ctx()
        .fonts_mut(|f| cut(text, room, |c| f.glyph_width(&font, c)));
    short.unwrap_or_else(|| text.to_owned())
}

/// `text` on one line in the room that is left.
fn line(ui: &mut Ui, text: &str, style: TextStyle, weak: bool) {
    let short = fitted(ui, text, &style, ui.available_width());
    let is_whole = short == text;
    let look = RichText::new(short).text_style(style);
    let look = if weak { look.weak() } else { look };
    let label = ui.add(Label::new(look).extend());
    if !is_whole {
        label.on_hover_text(text);
    }
}

fn text_cell(ui: &mut Ui, width: f32, text: &str, weak: bool) {
    cell(ui, width, |ui| line(ui, text, TextStyle::Body, weak));
}

/// The room of the name beside columns `others` wide.
fn name_room(ui: &Ui, others: &[f32]) -> f32 {
    let gaps = ui.spacing().item_spacing.x * others.len() as f32;
    (ui.available_width() - BAR - gaps - others.iter().sum::<f32>()).max(NAME)
}

/// The names of the columns; the box ticks every row where there are several.
fn head(ui: &mut Ui, lang: Lang, keeper: &SharedKeeper, asked: &[Asked]) {
    ui.horizontal(|ui| {
        let room = name_room(ui, &[KIND, TIME, UNSAVED]);
        if asked.len() > 1 {
            cell(ui, room, |ui| {
                let mut all = asked.iter().all(|a| a.checked);
                if ui.checkbox(&mut all, tr(lang, "recovery_all")).changed() {
                    for a in asked {
                        keeper.borrow_mut().check(&a.record.key, all);
                    }
                }
            });
        } else {
            text_cell(ui, room, tr(lang, "recovery_document"), true);
        }
        text_cell(ui, KIND, tr(lang, "recovery_kind"), true);
        text_cell(ui, TIME, tr(lang, "recovery_changed"), true);
        text_cell(ui, UNSAVED, tr(lang, "recovery_unsaved"), true);
    });
}

/// One document: its box and name with the columns, and below it where it is
/// stored and what was done in it.
fn document(ui: &mut Ui, lang: Lang, keeper: &SharedKeeper, asked: &Asked) {
    let record = &asked.record;
    let spacing = ui.spacing();
    let indent = spacing.icon_width + spacing.icon_spacing;
    ui.horizontal(|ui| {
        let room = name_room(ui, &[KIND, TIME, UNSAVED]);
        cell(ui, room, |ui| {
            let mut on = asked.checked;
            let name = fitted(ui, &record.name, &TextStyle::Button, room - indent);
            let is_whole = name == record.name;
            let tick = ui.checkbox(&mut on, name);
            if tick.changed() {
                keeper.borrow_mut().check(&record.key, on);
            }
            if !is_whole {
                tick.on_hover_text(&record.name);
            }
        });
        text_cell(ui, KIND, tr(lang, record.kind.label()), false);
        text_cell(ui, TIME, &record.changed_text(lang), false);
        text_cell(ui, UNSAVED, &record.unsaved_text(lang), false);
    });
    ui.horizontal(|ui| {
        ui.add_space(indent);
        let room = ui.available_width() - BAR;
        let notes = record.notes_text(lang);
        cell(ui, room, |ui| line(ui, &notes, TextStyle::Small, true));
    });
}

/// The records no document can be made of: closed, unless there is nothing
/// else to show (`open`).
fn unreadable(ui: &mut Ui, lang: Lang, keeper: &SharedKeeper, open: bool) {
    let damaged = keeper.borrow().asked_unreadable().to_vec();
    if damaged.is_empty() {
        return;
    }
    ui.add_space(8.0);
    let title = match damaged.len() {
        1 => tr(lang, "recovery_one_unreadable").to_owned(),
        n => tr(lang, "recovery_unreadable").replace("{}", &n.to_string()),
    };
    egui::CollapsingHeader::new(RichText::new(title).weak())
        .id_salt("recovery_unreadable")
        .default_open(open)
        .show(ui, |ui| {
            for record in &damaged {
                ui.horizontal(|ui| {
                    let room = name_room(ui, &[TIME, SIZE, REASON, BUTTON]);
                    text_cell(ui, room, &record.name_text(lang), false);
                    text_cell(ui, TIME, &record.written_text(lang), true);
                    text_cell(ui, SIZE, &record.size_text(), true);
                    text_cell(ui, REASON, &record.reason(lang), true);
                    if delete_button(ui, tr(lang, "recovery_delete")) {
                        keeper.borrow_mut().discard_unreadable(&record.key);
                    }
                });
            }
            if damaged.len() > 1 {
                ui.horizontal(|ui| {
                    let before = name_room(ui, &[BUTTON]);
                    ui.allocate_exact_size(egui::vec2(before, 0.0), Sense::hover());
                    if delete_button(ui, tr(lang, "recovery_delete_all")) {
                        keeper.borrow_mut().discard_all_unreadable();
                    }
                });
            }
        });
}

/// A button as wide as its column.
fn delete_button(ui: &mut Ui, text: &str) -> bool {
    let size = egui::vec2(BUTTON, ui.spacing().interact_size.y);
    ui.add_sized(size, egui::Button::new(text)).clicked()
}

/// Recover stands out, Later beside it; Discard stands apart and says what is
/// lost. Without a ticked document only Later has something to do.
fn buttons(ui: &mut Ui, lang: Lang, asked: &[Asked]) -> Option<Answer> {
    let any = asked.iter().any(|a| a.checked);
    let mut answer = None;
    ui.horizontal(|ui| {
        if !asked.is_empty() {
            let chosen = ui.visuals().selection;
            let text = RichText::new(tr(lang, Answer::Recover.label()));
            let main = egui::Button::new(text.strong().color(chosen.stroke.color));
            if ui.add_enabled(any, main.fill(chosen.bg_fill)).clicked() {
                answer = Some(Answer::Recover);
            }
        }
        if ui.button(tr(lang, Answer::Later.label())).clicked() {
            answer = Some(Answer::Later);
        }
        if !asked.is_empty() {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let discard = egui::Button::new(tr(lang, Answer::Discard.label()));
                if ui.add_enabled(any, discard).clicked() {
                    answer = Some(Answer::Discard);
                }
            });
        }
    });
    if !asked.is_empty() {
        ui.with_layout(Layout::top_down(Align::Max), |ui| {
            let loses = tr(lang, "recovery_discard_loses");
            line(ui, loses, TextStyle::Small, true);
        });
    }
    answer
}
