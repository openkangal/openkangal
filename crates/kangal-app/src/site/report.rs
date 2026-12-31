// SPDX-License-Identifier: AGPL-3.0-or-later
//! The window of a problem report (docs/design/site.md, "The report"): it
//! shows every part as it is sent, and only a person presses Send.

use super::App;
use eframe::egui::{self, RichText};
use kangal_core::i18n::{tr, Lang};
use kangal_core::site::{AccountState, Draft, Place, State};

const WIDTH: f32 = 460.0;
/// The most height the texts that are sent take.
const TEXTS_HEIGHT: f32 = 240.0;

/// A picture as a texture, with the file it was made from.
pub(super) type Shown = Option<(Vec<u8>, egui::TextureHandle)>;

enum Asked {
    Send,
    Save,
    Follow,
    Close,
}

impl App {
    pub(super) fn report_window(&mut self, ctx: &egui::Context) {
        if self.session.problem_report().is_none() {
            self.site.picture = None;
            self.site.note = None;
            return;
        }
        let lang = self.session.lang;
        let mut open = true;
        let mut asked = None;
        egui::Window::new(tr(lang, "problem_report_title"))
            .id(egui::Id::NULL.with("problem_report"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(WIDTH);
                let account = self.account_of_report(lang);
                if let Some(draft) = self.session.problem_report_mut() {
                    write_report(ui, draft, account.as_deref(), lang);
                }
                asked = match self.session.problem_report().map(|d| d.state().clone()) {
                    Some(State::Sent(page)) => self.report_sent(ui, page.as_deref(), lang),
                    Some(state) => self.report_open(ui, &state, lang),
                    None => None,
                };
            });
        if !open {
            asked = Some(Asked::Close);
        }
        match asked {
            Some(Asked::Send) => {
                self.site.note = self.session.send_problem_report().err();
                ctx.request_repaint();
            }
            Some(Asked::Save) => {
                self.session.keep_problem_report();
            }
            Some(Asked::Follow) => self.session.follow_problem_report(),
            Some(Asked::Close) => self.session.close_problem_report(),
            None => {}
        }
    }

    /// In whose name a report can go; `None`: nobody is signed in.
    fn account_of_report(&self, lang: Lang) -> Option<String> {
        match self.session.account_state() {
            AccountState::In { who, .. } => {
                let name = who.map_or(tr(lang, "acct_you"), |w| w.shown());
                Some(tr(lang, "pr_account").replacen("{}", name, 1))
            }
            _ => None,
        }
    }

    /// The thanks, and the address to follow the report at.
    fn report_sent(&mut self, ui: &mut egui::Ui, page: Option<&str>, lang: Lang) -> Option<Asked> {
        let mut asked = None;
        ui.label(RichText::new(tr(lang, "pr_sent")).strong());
        if let Some(page) = page {
            ui.add(egui::Label::new(tr(lang, "pr_link")).wrap());
            ui.add(egui::Label::new(RichText::new(page).monospace()).wrap());
            ui.horizontal(|ui| {
                if ui.button(tr(lang, "pr_copy")).clicked() {
                    ui.ctx().copy_text(page.to_owned());
                }
                if ui.button(tr(lang, "pr_follow")).clicked() {
                    asked = Some(Asked::Follow);
                }
            });
        }
        ui.add_space(6.0);
        self.support_buttons(ui);
        ui.add_space(6.0);
        if ui.button(tr(lang, "pr_close")).clicked() {
            asked = Some(Asked::Close);
        }
        asked
    }

    /// What is sent, how far it is, and the buttons.
    fn report_open(&mut self, ui: &mut egui::Ui, state: &State, lang: Lang) -> Option<Asked> {
        self.all_that_goes(ui, lang);
        let live = self.session.site_live();
        if live {
            let site = kangal_core::site::base(&self.session.cx.options);
            ui.horizontal(|ui| {
                ui.weak(tr(lang, "pr_goes_to").replacen("{}", &site, 1));
                self.site_links(ui, Place::Report);
            });
        }
        if let State::Failed(failure) = state {
            let mut text = tr(lang, "pr_failed").replacen("{}", tr(lang, failure.why), 1);
            if let Some(minutes) = failure.minutes {
                text.push(' ');
                text.push_str(&tr(lang, "pr_wait").replacen("{}", &minutes.to_string(), 1));
            }
            let colour = crate::tree_icons::failed_text(ui.visuals().dark_mode);
            ui.add(egui::Label::new(RichText::new(text).color(colour)).wrap());
        }
        let draft = self.session.problem_report()?;
        let ready = draft.is_open();
        // What is missing is said once Send was pressed, until it is there.
        let note = self.site.note;
        let why = draft.problem().filter(|_| note.is_some());
        let signed_out = "err_site_signed_out";
        if let Some(why) = why.or(note.filter(|n| *n == signed_out)) {
            let colour = crate::tree_icons::warned_text(ui.visuals().dark_mode);
            ui.add(egui::Label::new(RichText::new(tr(lang, why)).color(colour)).wrap());
        }
        ui.add_space(6.0);
        let mut asked = None;
        ui.horizontal(|ui| {
            let send = egui::Button::new(tr(lang, "pr_send"));
            if live && ui.add_enabled(ready, send).clicked() {
                asked = Some(Asked::Send);
            }
            if ui.button(tr(lang, "pr_save")).clicked() {
                asked = Some(Asked::Save);
            }
            if ui.button(tr(lang, "pr_close")).clicked() {
                asked = Some(Asked::Close);
            }
            if *state == State::Sending {
                ui.spinner();
                ui.label(tr(lang, "pr_sending"));
            }
        });
        asked
    }

    /// Every part of the report as it goes, folded up.
    fn all_that_goes(&mut self, ui: &mut egui::Ui, lang: Lang) {
        ui.add_space(6.0);
        ui.strong(tr(lang, "pr_all"));
        let Some(draft) = self.session.problem_report() else {
            return;
        };
        let shown = &mut self.site.picture;
        egui::ScrollArea::vertical()
            .max_height(TEXTS_HEIGHT)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                for part in draft.parts() {
                    let name = tr(lang, title_of(part.name));
                    let size = part.bytes.len().div_ceil(1024);
                    egui::CollapsingHeader::new(format!("{name} ({size} KB)"))
                        .id_salt(part.name)
                        .show(ui, |ui| match part.text() {
                            Some(text) => {
                                ui.add(egui::Label::new(RichText::new(text).monospace()).wrap());
                            }
                            None => {
                                if let Some(texture) = texture_of(ui.ctx(), shown, part.bytes) {
                                    let width = ui.available_width();
                                    ui.add(egui::Image::new(&texture).max_width(width));
                                }
                            }
                        });
                }
            });
        ui.add(egui::Label::new(RichText::new(tr(lang, "pr_never")).weak()).wrap());
    }
}

/// The rows a person fills in.
fn write_report(ui: &mut egui::Ui, draft: &mut Draft, account: Option<&str>, lang: Lang) {
    let label = ui.label(tr(lang, "pr_message"));
    let text = egui::TextEdit::multiline(&mut draft.message)
        .desired_rows(6)
        .desired_width(f32::INFINITY);
    ui.add(text).labelled_by(label.id);
    ui.add_space(4.0);
    ui.checkbox(&mut draft.with_log, tr(lang, "pr_log"));
    ui.checkbox(&mut draft.with_picture, tr(lang, "pr_picture"));
    if let Some(account) = account {
        ui.checkbox(&mut draft.with_account, account);
        if draft.with_account {
            // The site knows the address.
            return;
        }
        ui.weak(tr(lang, "pr_no_account"));
    }
    ui.checkbox(&mut draft.with_email, tr(lang, "pr_email"));
    if draft.with_email {
        let text = egui::TextEdit::singleline(&mut draft.email)
            .hint_text(tr(lang, "pr_email_hint"))
            .desired_width(f32::INFINITY);
        ui.add(text);
    }
}

/// The text key of a part's name.
fn title_of(part: &str) -> &'static str {
    match part {
        "message" => "pr_part_message",
        "report" => "pr_part_report",
        "language" => "pr_part_language",
        "log" => "pr_part_log",
        "screenshot" => "pr_part_screenshot",
        _ => "pr_part_email",
    }
}

/// `png` as a texture, made once.
fn texture_of(ctx: &egui::Context, shown: &mut Shown, png: &[u8]) -> Option<egui::TextureHandle> {
    if let Some((_, texture)) = shown.as_ref().filter(|(from, _)| from == png) {
        return Some(texture.clone());
    }
    let texture = ctx.load_texture("problem_report", decoded(png)?, Default::default());
    *shown = Some((png.to_vec(), texture.clone()));
    Some(texture)
}

/// A PNG of 8 bits, with or without transparency.
fn decoded(png: &[u8]) -> Option<egui::ColorImage> {
    let reader = png::Decoder::new(std::io::Cursor::new(png)).read_info();
    let mut reader = reader.ok()?;
    let mut buffer = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buffer).ok()?;
    if info.bit_depth != png::BitDepth::Eight {
        return None;
    }
    buffer.truncate(info.buffer_size());
    let size = [info.width as usize, info.height as usize];
    match info.color_type {
        png::ColorType::Rgb => Some(egui::ColorImage::from_rgb(size, &buffer)),
        png::ColorType::Rgba => Some(egui::ColorImage::from_rgba_unmultiplied(size, &buffer)),
        _ => None,
    }
}
