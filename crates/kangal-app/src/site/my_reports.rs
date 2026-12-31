// SPDX-License-Identifier: AGPL-3.0-or-later
//! The window of the person's own reports (docs/design/site.md, "My
//! reports"): the list, one report with its answers, and taking an earlier
//! report in.

use super::App;
use eframe::egui::{self, RichText};
use kangal_core::i18n::{tr, Lang};
use kangal_core::site::{pages, MyReport, WholeReport};

const WIDTH: f32 = 480.0;
const LIST_HEIGHT: f32 = 320.0;

enum Asked {
    SignIn,
    Page(u64),
    Read(String),
    Back,
    Answer,
    Claim,
    OnTheSite,
    Close,
}

impl App {
    pub(super) fn my_reports_window(&mut self, ctx: &egui::Context) {
        if !self.session.my_reports_open() {
            return;
        }
        let lang = self.session.lang;
        let mut open = true;
        let mut asked = None;
        egui::Window::new(tr(lang, "mr_title"))
            .id(egui::Id::NULL.with("my_reports"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(WIDTH);
                asked = if !self.session.signed_in() {
                    ui.add(egui::Label::new(tr(lang, "acct_why")).wrap());
                    let pressed = ui.button(tr(lang, "acct_sign_in")).clicked();
                    pressed.then_some(Asked::SignIn)
                } else if self.session.my_reports().one().is_some() {
                    self.one_report(ui, lang)
                } else {
                    self.list_of_reports(ui, lang)
                };
                self.reports_failure(ui, lang);
            });
        if !open {
            asked = Some(Asked::Close);
        }
        match asked {
            Some(Asked::SignIn) => self.session.sign_in(),
            Some(Asked::Page(page)) => self.session.ask_my_reports(page),
            Some(Asked::Read(id)) => self.session.read_my_report(&id),
            Some(Asked::Back) => self.session.leave_my_report(),
            Some(Asked::Answer) => self.session.answer_my_report(),
            Some(Asked::Claim) => self.session.claim_report(),
            Some(Asked::OnTheSite) => self.session.open_site(pages::ACCOUNT_REPORTS),
            Some(Asked::Close) => self.session.close_my_reports(),
            None => {}
        }
    }

    fn reports_failure(&self, ui: &mut egui::Ui, lang: Lang) {
        let Some(failure) = self.session.my_reports().failure() else {
            return;
        };
        let mut text = tr(lang, "mr_failed").replacen("{}", tr(lang, failure.why), 1);
        if let Some(minutes) = failure.minutes {
            text.push(' ');
            text.push_str(&tr(lang, "pr_wait").replacen("{}", &minutes.to_string(), 1));
        }
        let colour = crate::tree_icons::failed_text(ui.visuals().dark_mode);
        ui.add(egui::Label::new(RichText::new(text).color(colour)).wrap());
    }

    fn list_of_reports(&mut self, ui: &mut egui::Ui, lang: Lang) -> Option<Asked> {
        let mut asked = None;
        let reports = self.session.my_reports_mut();
        let busy = reports.is_busy();
        let (page, pages) = reports.page();
        egui::ScrollArea::vertical()
            .max_height(LIST_HEIGHT)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                for report in reports.list() {
                    if row(ui, report, busy, lang) {
                        asked = Some(Asked::Read(report.id.clone()));
                    }
                }
            });
        if page > 0 && reports.list().is_empty() {
            ui.weak(tr(lang, "mr_none"));
        }
        ui.horizontal(|ui| {
            if pages > 1 {
                let before = egui::Button::new(tr(lang, "mr_newer"));
                if ui.add_enabled(!busy && page > 1, before).clicked() {
                    asked = Some(Asked::Page(page - 1));
                }
                ui.label(format!("{page} / {pages}"));
                let after = egui::Button::new(tr(lang, "mr_older"));
                if ui.add_enabled(!busy && page < pages, after).clicked() {
                    asked = Some(Asked::Page(page + 1));
                }
            }
            if ui.button(tr(lang, "acct_on_site")).clicked() {
                asked = Some(Asked::OnTheSite);
            }
            if busy {
                ui.spinner();
            }
        });
        ui.separator();
        let label = ui.add(egui::Label::new(tr(lang, "mr_claim")).wrap());
        ui.horizontal(|ui| {
            let text = egui::TextEdit::singleline(&mut reports.claim).desired_width(WIDTH - 110.0);
            ui.add(text).labelled_by(label.id);
            let take = egui::Button::new(tr(lang, "mr_claim_do"));
            if ui.add_enabled(!busy, take).clicked() {
                asked = Some(Asked::Claim);
            }
        });
        asked
    }

    fn one_report(&mut self, ui: &mut egui::Ui, lang: Lang) -> Option<Asked> {
        let mut asked = None;
        let reports = self.session.my_reports_mut();
        let busy = reports.is_busy();
        if ui.button(tr(lang, "mr_back")).clicked() {
            asked = Some(Asked::Back);
        }
        if let Some(one) = reports.one() {
            egui::ScrollArea::vertical()
                .max_height(LIST_HEIGHT)
                .auto_shrink([false, true])
                .show(ui, |ui| all_that_was_said(ui, one, lang));
        }
        ui.separator();
        let label = ui.label(tr(lang, "mr_answer"));
        let text = egui::TextEdit::multiline(&mut reports.answer)
            .desired_rows(3)
            .desired_width(f32::INFINITY);
        ui.add(text).labelled_by(label.id);
        ui.horizontal(|ui| {
            let send = egui::Button::new(tr(lang, "mr_answer_do"));
            if ui.add_enabled(!busy, send).clicked() {
                asked = Some(Asked::Answer);
            }
            if busy {
                ui.spinner();
            }
        });
        asked
    }
}

/// `true` when it was pressed.
fn row(ui: &mut egui::Ui, report: &MyReport, busy: bool, lang: Lang) -> bool {
    let mut text = RichText::new(&report.message);
    if report.unread {
        text = text.strong();
    }
    let button = egui::Button::new(text).truncate().frame(false);
    let pressed = ui.add_enabled(!busy, button).clicked();
    ui.horizontal(|ui| {
        if let Some(sent) = &report.sent {
            ui.weak(sent);
        }
        ui.weak(tr(lang, report.state));
        if report.unread {
            ui.strong(tr(lang, "mr_unread"));
        }
    });
    ui.add_space(6.0);
    pressed
}

fn all_that_was_said(ui: &mut egui::Ui, one: &WholeReport, lang: Lang) {
    ui.horizontal(|ui| {
        ui.strong(tr(lang, one.state));
        if let Some(sent) = &one.sent {
            ui.weak(sent);
        }
        ui.weak(&one.version);
    });
    ui.add(egui::Label::new(&one.message).wrap());
    for said in &one.answers {
        ui.add_space(8.0);
        let who = match said.by_project {
            true => "mr_by_project",
            false => "mr_by_you",
        };
        ui.horizontal(|ui| {
            ui.strong(tr(lang, who));
            if let Some(sent) = &said.sent {
                ui.weak(sent);
            }
        });
        ui.add(egui::Label::new(&said.text).wrap());
    }
}
