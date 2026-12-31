// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the site and the newer version have in the panel of messages
//! (docs/design/site.md, "Notices"). The panel opens by itself for a fault of security
//! only.

use super::App;
use eframe::egui::{self, RichText};
use kangal_core::i18n::{tr, Lang};
use kangal_core::site::{pages, Check};

const LIST_HEIGHT: f32 = 320.0;

enum Asked {
    Open(Option<String>),
    Download,
    Reports,
    Read(String),
    Skip,
    Done(String),
    Check,
    Close,
}

impl App {
    /// Does something of the site stand in the panel?
    pub(in crate::app) fn site_has_messages(&self) -> bool {
        self.session.has_to_tell_of_notices()
            || self.session.newer_version().is_some()
            || self.session.unread_answers() > 0
            || self.session.notices().next().is_some()
    }

    /// The upper part of the panel.
    pub(in crate::app) fn site_messages(&mut self, ui: &mut egui::Ui, lang: Lang) {
        if !self.session.site_live() {
            return;
        }
        if self.session.has_to_tell_of_notices() {
            self.first_question(ui, egui::Sense::click());
            ui.separator();
        }
        let mut asked = self.newer_row(ui, lang);
        #[cfg(not(target_arch = "wasm32"))]
        self.update_row(ui, lang);
        asked = self.answers_row(ui, lang).or(asked);
        asked = self.notice_rows(ui, lang).or(asked);
        asked = self.check_row(ui, lang).or(asked);
        ui.separator();
        match asked {
            Some(Asked::Open(id)) => self.session.open_notice(id.as_deref()),
            Some(Asked::Download) => self.session.open_site(pages::DOWNLOAD),
            Some(Asked::Reports) => self.session.open_my_reports(),
            Some(Asked::Read(id)) => {
                // One thing at a time is asked: the report first, the list is known.
                self.session.read_my_report(&id);
                self.session.open_my_reports();
            }
            Some(Asked::Skip) => self.session.skip_newer_version(),
            Some(Asked::Done(id)) => self.session.done_with_notice(&id),
            Some(Asked::Check) => {
                let now = kangal_core::platform::now_secs().unwrap_or(0);
                self.session.check_for_newer(now);
                ui.ctx().request_repaint();
            }
            Some(Asked::Close) => self.session.close_notices(),
            None => {}
        }
    }

    /// The program says that it asks the site once a day, and nothing is asked before
    /// the person has answered. Over the view (messages_ui/floats.rs) `sense` keeps the
    /// Tab key away from the buttons.
    pub(in crate::app) fn first_question(&mut self, ui: &mut egui::Ui, sense: egui::Sense) {
        let lang = self.session.lang;
        ui.add(egui::Label::new(tr(lang, "nt_first")).wrap());
        ui.horizontal(|ui| {
            let mut button = |key: &str| {
                let button = egui::Button::new(tr(lang, key)).sense(sense);
                ui.add(button).clicked()
            };
            if button("nt_first_ok") {
                self.session.told_of_notices();
            }
            if self.session.may_decline_notices() && button("nt_first_no") {
                self.session.decline_notices();
            }
        });
    }

    fn newer_row(&self, ui: &mut egui::Ui, lang: Lang) -> Option<Asked> {
        let newer = self.session.newer_version()?;
        let mut asked = None;
        ui.strong(tr(lang, "nt_newer").replacen("{}", &newer.name, 1));
        if newer.fault {
            let colour = crate::tree_icons::warned_text(ui.visuals().dark_mode);
            let text = RichText::new(tr(lang, "nt_fault")).color(colour);
            ui.add(egui::Label::new(text).wrap());
        }
        ui.horizontal_wrapped(|ui| {
            if newer.page.is_some() && ui.button(tr(lang, "nt_new")).clicked() {
                asked = Some(Asked::Open(None));
            }
            // Where the program can take it by itself, update_row has the button.
            if !self.updates_itself() && ui.button(tr(lang, "nt_download")).clicked() {
                asked = Some(Asked::Download);
            }
            if !newer.fault && ui.button(tr(lang, "nt_skip")).clicked() {
                asked = Some(Asked::Skip);
            }
            if ui.button(tr(lang, "nt_later")).clicked() {
                asked = Some(Asked::Close);
            }
        });
        ui.separator();
        asked
    }

    /// Does the program put a newer version in place itself? A browser has the newest
    /// one when the page is loaded again.
    fn updates_itself(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        return self.site.update.is_possible();
        #[cfg(target_arch = "wasm32")]
        false
    }

    /// Answers to the person's own reports.
    fn answers_row(&self, ui: &mut egui::Ui, lang: Lang) -> Option<Asked> {
        if self.session.unread_answers() == 0 {
            return None;
        }
        ui.strong(tr(lang, "nt_answers"));
        let mut asked = None;
        let reports = self.session.my_reports();
        for report in reports.list().iter().filter(|r| r.unread) {
            let button = egui::Button::new(&report.message).truncate().frame(false);
            if ui.add_enabled(!reports.is_busy(), button).clicked() {
                asked = Some(Asked::Read(report.id.clone()));
            }
        }
        if ui.button(tr(lang, "acct_reports")).clicked() {
            asked = Some(Asked::Reports);
        }
        ui.separator();
        asked
    }

    fn notice_rows(&self, ui: &mut egui::Ui, lang: Lang) -> Option<Asked> {
        let mut asked = None;
        egui::ScrollArea::vertical()
            .id_salt("site_notices")
            .max_height(LIST_HEIGHT)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                for notice in self.session.notices() {
                    ui.push_id(&notice.id, |ui| {
                        ui.add(egui::Label::new(RichText::new(&notice.title).strong()).wrap());
                        if let Some(date) = &notice.date {
                            ui.weak(date);
                        }
                        ui.add(egui::Label::new(&notice.text).wrap());
                        ui.horizontal(|ui| {
                            if notice.page.is_some() && ui.button(tr(lang, "nt_open")).clicked() {
                                asked = Some(Asked::Open(Some(notice.id.clone())));
                            }
                            if ui.button(tr(lang, "nt_done")).clicked() {
                                asked = Some(Asked::Done(notice.id.clone()));
                            }
                        });
                        ui.add_space(8.0);
                    });
                }
            });
        asked
    }

    fn check_row(&self, ui: &mut egui::Ui, lang: Lang) -> Option<Asked> {
        let check = self.session.notices_check();
        let mut asked = None;
        ui.horizontal(|ui| {
            let button = egui::Button::new(tr(lang, "nt_check"));
            let may = check != Check::Asking && !self.session.has_to_tell_of_notices();
            if ui.add_enabled(may, button).clicked() {
                asked = Some(Asked::Check);
            }
            match check {
                Check::None => {}
                Check::Asking => {
                    ui.spinner();
                }
                Check::Answered if self.session.newer_version().is_none() => {
                    ui.weak(tr(lang, "nt_current"));
                }
                Check::Answered => {}
                Check::Unreached => {
                    ui.weak(tr(lang, "nt_unreached"));
                }
            }
        });
        asked
    }
}
