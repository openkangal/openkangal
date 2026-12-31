// SPDX-License-Identifier: AGPL-3.0-or-later
//! The window of the account (docs/design/site.md, "The account"): the code
//! to compare, who is signed in, and signing out.

use super::App;
use eframe::egui::{self, RichText};
use kangal_core::i18n::{tr, Lang};
use kangal_core::site::{pages, AccountState, Place, Stays};

const WIDTH: f32 = 380.0;

enum Asked {
    SignIn,
    Cancel,
    OpenPage,
    MyReports,
    OnTheSite,
    SignOut,
    Close,
}

impl App {
    /// The rows of the Help menu; `true` when one was pressed.
    pub(super) fn account_menu(&mut self, ui: &mut egui::Ui) -> bool {
        if !self.session.accounts_live() {
            return false;
        }
        let lang = self.session.lang;
        let signed_in = self.session.signed_in();
        if !signed_in {
            let pressed = ui.button(tr(lang, "acct_sign_in_menu")).clicked();
            if pressed {
                self.session.sign_in();
            }
            return pressed;
        }
        if ui.button(tr(lang, "acct_account_menu")).clicked() {
            self.session.open_account();
            return true;
        }
        if ui.button(tr(lang, "acct_reports_menu")).clicked() {
            self.session.open_my_reports();
            return true;
        }
        if ui.button(tr(lang, "acct_sign_out")).clicked() {
            self.session.sign_out();
            return true;
        }
        false
    }

    pub(super) fn account_window(&mut self, ctx: &egui::Context) {
        if !self.session.account_open() {
            return;
        }
        let lang = self.session.lang;
        let mut open = true;
        let mut asked = None;
        egui::Window::new(tr(lang, "acct_title"))
            .id(egui::Id::NULL.with("site_account"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(WIDTH);
                asked = match self.session.account_state() {
                    AccountState::Out => signed_out(ui, lang),
                    AccountState::Asking => asking(ui, lang),
                    AccountState::Waiting {
                        code,
                        address,
                        left,
                    } => waiting(ui, code, &address, left, lang),
                    AccountState::In { who, stays } => {
                        let who = who.map(|w| (w.name.as_str(), w.email.as_str()));
                        signed_in(ui, who, stays, lang)
                    }
                };
                if let Some(note) = self.session.account_note() {
                    let colour = crate::tree_icons::warned_text(ui.visuals().dark_mode);
                    ui.add_space(6.0);
                    ui.add(egui::Label::new(RichText::new(tr(lang, note)).color(colour)).wrap());
                }
                if !self.session.signed_in() {
                    ui.add_space(6.0);
                    self.site_links(ui, Place::Report);
                }
            });
        if !open {
            asked = Some(Asked::Close);
        }
        match asked {
            Some(Asked::SignIn) => self.session.sign_in(),
            Some(Asked::Cancel) => self.session.cancel_sign_in(),
            Some(Asked::OpenPage) => self.session.open_sign_in_page(),
            Some(Asked::MyReports) => self.session.open_my_reports(),
            Some(Asked::OnTheSite) => self.session.open_site(pages::ACCOUNT),
            Some(Asked::SignOut) => self.session.sign_out(),
            Some(Asked::Close) => self.session.close_account(),
            None => {}
        }
    }
}

fn wrapped(ui: &mut egui::Ui, lang: Lang, key: &'static str) {
    ui.add(egui::Label::new(tr(lang, key)).wrap());
}

fn signed_out(ui: &mut egui::Ui, lang: Lang) -> Option<Asked> {
    wrapped(ui, lang, "acct_why");
    ui.add_space(6.0);
    wrapped(ui, lang, "acct_sent");
    ui.add_space(6.0);
    wrapped(ui, lang, "acct_password");
    ui.add_space(6.0);
    let pressed = ui.button(tr(lang, "acct_sign_in")).clicked();
    pressed.then_some(Asked::SignIn)
}

fn asking(ui: &mut egui::Ui, lang: Lang) -> Option<Asked> {
    ui.horizontal(|ui| {
        ui.spinner();
        ui.label(tr(lang, "acct_asking"));
    });
    let pressed = ui.button(tr(lang, "acct_cancel")).clicked();
    pressed.then_some(Asked::Cancel)
}

/// The code and the address stand there for another device too, when no
/// browser opens on this one.
fn waiting(ui: &mut egui::Ui, code: &str, address: &str, left: u64, lang: Lang) -> Option<Asked> {
    let mut asked = None;
    wrapped(ui, lang, "acct_compare");
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new(code).monospace().size(32.0).strong());
        if ui.button(tr(lang, "acct_copy_code")).clicked() {
            ui.ctx().copy_text(code.to_owned());
        }
    });
    let time = format!("{}:{:02}", left / 60, left % 60);
    ui.weak(tr(lang, "acct_left").replacen("{}", &time, 1));
    ui.add_space(6.0);
    wrapped(ui, lang, "acct_password");
    ui.add_space(6.0);
    wrapped(ui, lang, "acct_other_device");
    ui.horizontal(|ui| {
        ui.monospace(address);
        if ui.button(tr(lang, "pr_copy")).clicked() {
            ui.ctx().copy_text(address.to_owned());
        }
    });
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if ui.button(tr(lang, "acct_open_page")).clicked() {
            asked = Some(Asked::OpenPage);
        }
        if ui.button(tr(lang, "acct_cancel")).clicked() {
            asked = Some(Asked::Cancel);
        }
        ui.spinner();
        ui.weak(tr(lang, "acct_waiting"));
    });
    asked
}

fn signed_in(
    ui: &mut egui::Ui,
    who: Option<(&str, &str)>,
    stays: Stays,
    lang: Lang,
) -> Option<Asked> {
    let mut asked = None;
    wrapped(ui, lang, "acct_in");
    if let Some((name, email)) = who {
        ui.strong(name);
        ui.label(email);
    }
    if stays == Stays::ThisRun {
        ui.add_space(6.0);
        wrapped(ui, lang, "acct_this_run");
    }
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if ui.button(tr(lang, "acct_reports")).clicked() {
            asked = Some(Asked::MyReports);
        }
        if ui.button(tr(lang, "acct_on_site")).clicked() {
            asked = Some(Asked::OnTheSite);
        }
        if ui.button(tr(lang, "acct_sign_out")).clicked() {
            asked = Some(Asked::SignOut);
        }
    });
    asked
}
