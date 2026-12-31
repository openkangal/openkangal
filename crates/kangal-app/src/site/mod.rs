// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the window shows of the project's site (docs/design/site.md). What
//! goes to it and when is the session's; the link to the network and the
//! store for a sign-in are the window's.

mod account;
mod my_reports;
mod notices;
mod report;
#[cfg(not(target_arch = "wasm32"))]
pub(super) mod update;

use super::App;
use eframe::egui;
use kangal_core::i18n::tr;
use kangal_core::site::{pages, AccountState, Draft, Link, Place, Store};
use std::time::Duration;

/// How often a reply is looked for.
const LOOK_AGAIN: Duration = Duration::from_millis(200);
/// How often it is seen whether to ask for a sign-in again.
const ASK_AGAIN: Duration = Duration::from_secs(1);
/// Under this name the preferences keep what is known of the notices.
pub(crate) const NOTICES_KEY: &str = "notices";

/// The link to the site, and what its windows remember.
pub(super) struct SiteDesk {
    link: Box<dyn Link>,
    store: Box<dyn Store>,
    picture: report::Shown,
    /// Why Send did nothing (a text key).
    note: Option<&'static str>,
    #[cfg(not(target_arch = "wasm32"))]
    update: update::Desk,
}

/// Tests must not look into the store of the person who runs them.
#[cfg(test)]
#[derive(Default)]
struct NoStore(Vec<kangal_core::site::Kept>);

#[cfg(test)]
impl Store for NoStore {
    fn start(&mut self, order: kangal_core::site::Order) {
        use kangal_core::site::{Kept, Order, Outcome};
        let (base, outcome) = match order {
            Order::Look { base } => (base, Outcome::NotFound),
            Order::Keep { base, .. } => (base, Outcome::NotStored),
            Order::Forget { base } => (base, Outcome::Forgotten),
        };
        self.0.push(Kept { base, outcome });
    }

    fn poll(&mut self) -> Option<kangal_core::site::Kept> {
        self.0.pop()
    }
}

/// Nor ask the site of the project: a site that is not reached.
#[cfg(test)]
#[derive(Default)]
struct NoLink(Vec<kangal_core::site::About>);

#[cfg(test)]
impl Link for NoLink {
    fn start(&mut self, request: kangal_core::site::Request) {
        self.0.push(request.about);
    }

    fn poll(&mut self) -> Option<kangal_core::site::Reply> {
        let about = self.0.pop()?;
        Some(kangal_core::site::Reply {
            about,
            answer: None,
        })
    }
}

impl Default for SiteDesk {
    fn default() -> SiteDesk {
        SiteDesk {
            #[cfg(test)]
            link: Box::<NoLink>::default(),
            #[cfg(not(test))]
            link: kangal_net::link(),
            #[cfg(test)]
            store: Box::<NoStore>::default(),
            #[cfg(not(test))]
            store: kangal_net::store(),
            picture: None,
            note: None,
            #[cfg(not(target_arch = "wasm32"))]
            update: update::Desk::default(),
        }
    }
}

impl App {
    #[cfg(test)]
    pub(super) fn set_site_link(&mut self, link: Box<dyn Link>) {
        self.site.link = link;
    }

    #[cfg(test)]
    pub(super) fn set_site_store(&mut self, store: Box<dyn Store>) {
        self.site.store = store;
    }

    /// Once a frame. Without the site and without a report it does nothing.
    pub(super) fn site_work(&mut self, ctx: &egui::Context) {
        if self.session.site_live() {
            let now = kangal_core::platform::now_secs().unwrap_or(0);
            self.session.ask_for_notices(now);
            if self.session.serve_site(self.site.link.as_mut(), now) {
                ctx.request_repaint_after(LOOK_AGAIN);
            }
            if self.session.serve_store(self.site.store.as_mut()) {
                ctx.request_repaint_after(LOOK_AGAIN);
            }
            if matches!(self.session.account_state(), AccountState::Waiting { .. }) {
                ctx.request_repaint_after(ASK_AGAIN);
            }
            if let Some(known) = self.session.take_notices_change() {
                self.prefs.set(NOTICES_KEY, known);
            }
            #[cfg(not(target_arch = "wasm32"))]
            self.update_work(ctx);
        }
        if self.picture.is_some() {
            // The windows would stand in the picture.
            return;
        }
        let draft = self.session.problem_report();
        if draft.is_some_and(Draft::wants_picture) {
            self.take_report_picture();
            ctx.request_repaint();
            return;
        }
        self.report_window(ctx);
        self.account_window(ctx);
        self.my_reports_window(ctx);
    }

    /// The button to the support page, and the one that hides both.
    pub(super) fn support_buttons(&mut self, ui: &mut egui::Ui) {
        if !self.session.shows_support() {
            return;
        }
        let lang = self.session.lang;
        ui.horizontal(|ui| {
            let support = ui.button(tr(lang, "site_support"));
            let support = support.on_hover_text(tr(lang, "site_support_hover"));
            if support.clicked() {
                self.session.open_site(pages::SUPPORT);
            }
            let hide = ui.small_button(tr(lang, "site_support_hide"));
            let hide = hide.on_hover_text(tr(lang, "site_support_hide_hover"));
            if hide.clicked() {
                self.session.hide_support();
            }
        });
    }

    /// The support buttons in a corner of the view while nothing is open.
    pub(super) fn support_at_start(&mut self, ctx: &egui::Context) {
        if !self.session.shows_support() {
            return;
        }
        let corner = self.viewport.rect().right_bottom() - egui::vec2(16.0, 16.0);
        egui::Area::new(egui::Id::unique("support_at_start"))
            .order(egui::Order::Background)
            .fixed_pos(corner)
            .pivot(egui::Align2::RIGHT_BOTTOM)
            .show(ctx, |ui| self.support_buttons(ui));
    }

    /// What the Help menu has of the site; `true` when one was pressed.
    pub(super) fn site_menu(&mut self, ui: &mut egui::Ui) -> bool {
        if !self.session.site_live() {
            return false;
        }
        ui.separator();
        let lang = self.session.lang;
        if ui.button(tr(lang, "site_notices_menu")).clicked() {
            self.session.open_notices();
            return true;
        }
        self.account_menu(ui) || self.site_links(ui, Place::Help)
    }

    /// The links to pages of the site that stand at `place`, one below the
    /// other; `true` when one was pressed.
    pub(super) fn site_links(&mut self, ui: &mut egui::Ui, place: Place) -> bool {
        let lang = self.session.lang;
        let mut pressed = None;
        for page in self.session.site_links(place) {
            let text = tr(lang, page.text);
            let link = match place {
                Place::Help => ui.button(text),
                _ => ui.link(text),
            };
            if link.clicked() {
                pressed = Some(page.name);
            }
        }
        if let Some(name) = pressed {
            self.session.open_site(name);
        }
        pressed.is_some()
    }
}
