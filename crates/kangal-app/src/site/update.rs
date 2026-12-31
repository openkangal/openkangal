// SPDX-License-Identifier: AGPL-3.0-or-later
//! The newer version, taken by the press of a button (docs/design/site.md, "The
//! update"). What is fetched, checked and exchanged is `kangal-update`; here are its
//! buttons, and the ordinary Exit before the exchange.
//!
//! Nothing here can be reached by an agent or a macro: which program runs on this
//! computer is the person's to say.

use super::App;
use eframe::egui;
use kangal_core::i18n::{tr, Lang};
use kangal_core::messages::{Kind, Source};
use kangal_core::site::pages;
use kangal_core::version::is_newer;
use kangal_update::place::Place;
use kangal_update::start::Leaving;
use kangal_update::work::{Ask, State, Work};
use kangal_update::{key, list, start, Why};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

const LOOK_AGAIN: Duration = Duration::from_millis(200);
/// The picture is on the screen when the pass after it begins.
const DRAWN: u8 = 2;

/// What the window leaves to be done when it is gone.
///
/// Decision: here and not in the application, which goes with its window; the
/// exchange waits for a new program and must not be seen as a window that hangs.
static LEFT: Mutex<Option<(Lang, Leaving)>> = Mutex::new(None);

pub(super) struct Desk {
    /// The key of the project; none: the button opens the page as before.
    key: Option<[u8; 32]>,
    place: Option<Place>,
    work: Option<Work>,
    /// The person was told what the work has come to.
    shown: bool,
    /// Restart Now was pressed and Exit asks its questions.
    leaves: bool,
    /// Why it cannot restart now.
    note: Option<String>,
    passes: u8,
}

impl Default for Desk {
    fn default() -> Desk {
        let program = std::env::current_exe().ok();
        // The version before says why it is here again.
        let failed = start::failed_before();
        Desk {
            key: key::of_the_project(),
            place: program.and_then(|p| Place::of(&p)),
            work: failed.map(|why| Work::at(State::Failed(why))),
            shown: false,
            leaves: false,
            note: None,
            passes: 0,
        }
    }
}

impl Desk {
    pub(super) fn is_possible(&self) -> bool {
        self.key.is_some() && self.place.is_some() && list::system().is_some()
    }

    fn drop_work(&mut self) {
        self.work = None;
        self.note = None;
        self.leaves = false;
    }
}

/// The text of `why`, with what the system said.
pub(in crate::app) fn words(lang: Lang, why: &Why) -> String {
    let text = tr(lang, why.key());
    match why.more() {
        Some(more) if !more.is_empty() => format!("{text} ({more})"),
        _ => text.to_owned(),
    }
}

/// What was left to do, once.
pub(in crate::app) fn take_left() -> Option<(Lang, Leaving)> {
    LEFT.lock().unwrap_or_else(PoisonError::into_inner).take()
}

/// Is version `signed` older than the one the site `told` of? The notice is not
/// signed and may be ahead of the list by a slip; or somebody holds the list back.
fn is_older(signed: &str, told: &str) -> bool {
    let order = kangal_core::version::order;
    order(signed)
        .zip(order(told))
        .is_some_and(|(signed, told)| signed < told)
}

enum Pressed {
    Update,
    Cancel,
    Restart,
    Page,
}

impl App {
    /// Once a frame: says when the package is ready, or why there is none.
    pub(super) fn update_work(&mut self, ctx: &egui::Context) {
        // A person who stopped the questions of Exit goes on working.
        let still = self.session.quit || self.session.is_leaving();
        self.site.update.leaves &= still;
        let Some(state) = self.site.update.work.as_ref().map(Work::state) else {
            return;
        };
        if !matches!(state, State::Ready(_) | State::Failed(_)) {
            ctx.request_repaint_after(LOOK_AGAIN);
            return;
        }
        if std::mem::replace(&mut self.site.update.shown, true) {
            return;
        }
        // Told like any message; its buttons stand on top of the panel.
        let (kind, text) = match &state {
            State::Ready(version) => {
                let text = tr(self.session.lang, "upd_ready").replacen("{}", version, 1);
                (Kind::Done, text)
            }
            State::Failed(why) => (Kind::Error, words(self.session.lang, why)),
            _ => return,
        };
        let now = kangal_core::platform::now_secs();
        let source = Source::default();
        self.session
            .messages_mut()
            .add(kind, &text, source, now, false);
        // By hand it can still be done, and that is all that can.
        if matches!(state, State::Failed(Why::Folder(_) | Why::Managed)) {
            self.session.open_site(pages::DOWNLOAD);
        }
    }

    /// The buttons and the progress, in the panel of messages.
    pub(super) fn update_row(&mut self, ui: &mut egui::Ui, lang: Lang) {
        let desk = &self.site.update;
        let state = desk.work.as_ref().map(Work::state);
        if state.is_none() && !(desk.is_possible() && self.session.newer_version().is_some()) {
            return;
        }
        let mut pressed = None;
        let mut button = |ui: &mut egui::Ui, key: &str, what: Pressed| {
            if ui.button(tr(lang, key)).clicked() {
                pressed = Some(what);
            }
        };
        match state {
            None => {
                let text = egui::Label::new(tr(lang, "upd_what"));
                ui.add(text.wrap());
                button(ui, "upd_update", Pressed::Update);
            }
            Some(State::Ready(version)) => {
                let text = tr(lang, "upd_ready").replacen("{}", &version, 1);
                ui.add(egui::Label::new(text).wrap());
                let told = self.session.newer_version().map(|n| n.number.as_str());
                if let Some(told) = told.filter(|told| is_older(&version, told)) {
                    let text = tr(lang, "upd_older").replacen("{}", told, 1);
                    let text = text.replacen("{}", &version, 1);
                    let colour = crate::tree_icons::warned_text(ui.visuals().dark_mode);
                    let text = egui::RichText::new(text).color(colour);
                    ui.add(egui::Label::new(text).wrap());
                }
                button(ui, "upd_restart", Pressed::Restart);
            }
            Some(State::Failed(why)) => {
                let colour = crate::tree_icons::warned_text(ui.visuals().dark_mode);
                let text = egui::RichText::new(words(lang, &why)).color(colour);
                ui.add(egui::Label::new(text).wrap());
                ui.horizontal(|ui| {
                    if desk.is_possible() {
                        button(ui, "upd_again", Pressed::Update);
                    }
                    button(ui, "nt_download", Pressed::Page);
                });
            }
            Some(going) => {
                progress(ui, lang, &going);
                button(ui, "upd_cancel", Pressed::Cancel);
            }
        }
        if let Some(note) = &desk.note {
            ui.add(egui::Label::new(note).wrap());
        }
        ui.separator();
        match pressed {
            Some(Pressed::Update) => self.begin_update(ui.ctx()),
            Some(Pressed::Cancel) => self.site.update.drop_work(),
            Some(Pressed::Restart) => self.restart_updated(ui.ctx()),
            Some(Pressed::Page) => self.session.open_site(pages::DOWNLOAD),
            None => {}
        }
    }

    fn begin_update(&mut self, ctx: &egui::Context) {
        let desk = &mut self.site.update;
        let (Some(key), Some(place), Some(system)) = (desk.key, &desk.place, list::system()) else {
            return;
        };
        let place = place.clone();
        desk.drop_work();
        let (list, name) = self.session.site_question(list::PATH);
        desk.shown = false;
        desk.work = Some(Work::begin(Ask {
            list,
            key,
            system: system.to_owned(),
            place,
            is_newer,
            net: Box::new(kangal_net::Files::new(name)),
        }));
        ctx.request_repaint_after(LOOK_AGAIN);
    }

    /// Why the program cannot be exchanged now. What another window or a program of
    /// others does here is told and never ended.
    fn holds_update_up(&self) -> Option<String> {
        let lang = self.session.lang;
        if self.jobs.busy() || self.session.runs_go() {
            return Some(tr(lang, "upd_computes").to_owned());
        }
        let friends = kangal_commands::computed_for();
        if !friends.is_empty() {
            let text = tr(lang, "upd_for_others");
            return Some(text.replacen("{}", &friends.join(", "), 1));
        }
        let now = kangal_core::platform::now_secs();
        let others = self.recovery_keeper();
        if others.is_some_and(|keeper| keeper.borrow().has_others(now)) {
            return Some(tr(lang, "upd_others").to_owned());
        }
        None
    }

    /// Restart Now: Exit with its ordinary questions; the rest follows when the
    /// window is gone.
    fn restart_updated(&mut self, ctx: &egui::Context) {
        self.site.update.note = self.holds_update_up();
        if self.site.update.note.is_some() {
            return;
        }
        self.session.close_notices();
        self.site.update.leaves = true;
        self.session.run("exit");
        ctx.request_repaint();
    }

    /// The questions of Exit are answered: leaves the exchange, and the documents to
    /// open after it, to `main`.
    pub(in crate::app) fn leave_update(&mut self) {
        if !self.session.quit || !std::mem::take(&mut self.site.update.leaves) {
            return;
        }
        let ready = self.site.update.work.as_mut().and_then(Work::take_ready);
        let Some(mut leaving) = ready else {
            return;
        };
        let options = crate::app::window::options_given(std::env::args().skip(1));
        leaving.arguments = options;
        leaving.arguments.extend(self.session.open_files());
        let mut left = LEFT.lock().unwrap_or_else(PoisonError::into_inner);
        *left = Some((self.session.lang, leaving));
    }

    /// The window has drawn: a program that was just updated says so, once.
    pub(in crate::app) fn has_drawn(&mut self, ctx: &egui::Context) {
        let passes = &mut self.site.update.passes;
        if *passes > DRAWN {
            return;
        }
        *passes += 1;
        if *passes > DRAWN {
            start::came_up();
        } else {
            ctx.request_repaint();
        }
    }
}

/// How far it is: what has come of the package, in megabytes.
fn progress(ui: &mut egui::Ui, lang: Lang, state: &State) {
    let State::Fetching(come, all) = state else {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(tr(
                lang,
                match state {
                    State::Asking => "upd_asking",
                    _ => "upd_unpacking",
                },
            ));
        });
        return;
    };
    let mega = |bytes: u64| format!("{:.1}", bytes as f64 / 1e6);
    let text = tr(lang, "upd_fetching").replacen("{}", &mega(*come), 1);
    ui.label(text.replacen("{}", &mega(*all), 1));
    let share = *come as f64 / (*all).max(1) as f64;
    ui.add(egui::ProgressBar::new(share as f32));
}

#[cfg(test)]
impl App {
    /// An update that stands at `state`, in a program that takes lists of `key`.
    pub(in crate::app) fn set_update(&mut self, key: [u8; 32], state: Option<State>) {
        let place = std::path::Path::new("/nowhere/at-all");
        self.site.update = Desk {
            key: Some(key),
            place: Some(Place {
                folder: place.to_owned(),
                program: place.join("program"),
            }),
            work: state.map(Work::at),
            ..Desk::default()
        };
    }

    /// Whether the update waits for the questions of Exit.
    pub(in crate::app) fn update_leaves(&self) -> bool {
        self.site.update.leaves
    }
}
