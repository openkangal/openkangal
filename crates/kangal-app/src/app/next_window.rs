// SPDX-License-Identifier: AGPL-3.0-or-later
//! The windows of a run, one after the other, and what is left when the next
//! one does not open (docs/design/renderer.md "A lost device"): the unsaved
//! work goes to the recovery records and the program is started anew, which
//! asks about them. Nothing is tried twice, so nothing can go round forever.

use super::window::Kept;
use super::App;
use kangal_core::i18n::{tr, Lang};
use std::cell::Cell;
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};
use std::process::ExitCode;
use std::rc::Rc;

/// Set for a program that this one started in its place.
const IN_PLACE: &str = kangal_core::name::variable!("IN_PLACE");

/// Runs `open` until a window ends without another to follow. `open` gives
/// back when its window is gone; it sets the mark once the window is there.
/// `Some`: the application whose next window did not open.
pub fn run<E: std::fmt::Display>(
    kept: &Kept,
    mut open: impl FnMut(Kept, Rc<Cell<bool>>) -> Result<(), E>,
) -> Result<Option<Box<App>>, E> {
    loop {
        let opened = Rc::new(Cell::new(false));
        let window = AssertUnwindSafe(|| open(kept.clone(), opened.clone()));
        let ended = catch_unwind(window);
        if kept.borrow().is_none() {
            return ended
                .unwrap_or_else(|panic| resume_unwind(panic))
                .map(|()| None);
        }
        if opened.get() {
            log::warn!("the graphics device was lost: another window opens");
            let_go_of_device(kept);
            continue;
        }
        match ended {
            Ok(Err(e)) => log::error!("no other window could be opened: {e}"),
            _ => log::error!("no other window could be opened"),
        }
        return Ok(kept.borrow_mut().take());
    }
}

/// Nothing of this program holds on to the device that is gone, neither the
/// application between the windows nor the solvers. A driver that fails on the
/// way is no reason to lose the documents.
fn let_go_of_device(kept: &Kept) {
    let all = AssertUnwindSafe(|| {
        if let Some(app) = kept.borrow_mut().as_mut() {
            app.let_go_of_device();
        }
        kangal_card::let_go();
    });
    if catch_unwind(all).is_err() {
        log::error!("the graphics device that was lost could not be given back");
    }
}

/// What the application left for the program that takes its place.
pub(crate) struct Left {
    /// The files of the documents without unsaved changes.
    pub files: Vec<String>,
    /// The documents whose unsaved changes could not be kept.
    pub lost: Vec<String>,
}

/// Starts the program anew with what `app` leaves; says so where that is not
/// possible.
pub fn start_anew(mut app: Box<App>) -> ExitCode {
    let lang = app.session.lang;
    let left = app.leave_for_next();
    // The port for agents is free for the next one when this program ends.
    drop(app);
    if !left.lost.is_empty() {
        let text = tr(lang, "window_gone_lost").replace("{}", &left.lost.join(", "));
        tell(lang, &text);
    }
    let options = super::window::options_given(std::env::args().skip(1));
    let started = std::env::current_exe().and_then(|program| {
        let mut command = std::process::Command::new(program);
        command.args(options).args(&left.files).env(IN_PLACE, "1");
        // A new version that has not drawn yet leaves that to the next one.
        kangal_update::start::hand_on(&mut command);
        command.spawn()
    });
    match started {
        Ok(next) => {
            kangal_update::start::stand_by(next);
            ExitCode::SUCCESS
        }
        Err(e) => {
            log::error!("the program could not be started anew: {e}");
            tell(lang, tr(lang, "window_gone"));
            ExitCode::FAILURE
        }
    }
}

/// The first window did not open. Said aloud by a program that was started
/// in the place of another: nobody reads what it prints.
pub fn not_opened(e: &dyn std::fmt::Display) {
    log::error!("the window could not be opened: {e}");
    if std::env::var_os(IN_PLACE).is_some() {
        tell(Lang::En, tr(Lang::En, "window_gone"));
    }
}

/// The window is closed. Puts the newer version in place where the person asked for
/// that (site/update.rs); it is told here only when no program could be started.
pub fn update_at_end() -> ExitCode {
    let Some((lang, leaving)) = super::site::update::take_left() else {
        return ExitCode::SUCCESS;
    };
    // This program waits without a window until the new one has drawn: it takes no
    // work of others meanwhile, and leaves the port to the new one.
    kangal_commands::stop_computing_for_others();
    match kangal_update::start::finish(&leaving) {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            tell(lang, &super::site::update::words(lang, &why));
            ExitCode::FAILURE
        }
    }
}

fn tell(lang: Lang, text: &str) {
    log::error!("{text}");
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title(tr(lang, "window_gone_title"))
        .set_description(text)
        .show();
}
