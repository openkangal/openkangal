// SPDX-License-Identifier: AGPL-3.0-or-later
//! The window's log: the core's backend (`kangal_core::diag::logger`,
//! docs/design/diagnostics.md) writing to stderr and, on the desktop, to
//! `openkangal.log` next to the preferences (prefs.rs), because a release
//! build on Windows has no console. On the web the records go to the
//! browser console through eframe's `WebLogger`. Panics are logged too, so
//! a crash leaves a trace in the file. `OPENKANGAL_LOG` says what is logged
//! (default: warnings and errors; Tools > Options > Files > Log detail).

use kangal_core::diag::logger::{self, Settings};

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use std::path::PathBuf;

    /// `openkangal.log` in the application's folder.
    pub fn path() -> Option<PathBuf> {
        crate::app::prefs::native::dir().map(|d| d.join(kangal_core::name::LOG_FILE))
    }
}

/// Installs the logger and the panic hook (once, at start-up; a second call
/// does nothing). Call after the clock is installed, so lines carry the time.
pub fn init() {
    #[cfg(not(target_arch = "wasm32"))]
    let settings = Settings {
        stderr: true,
        file: native::path().map(|p| p.display().to_string()),
        forward: None,
    };
    // The browser console gets what passes the core's filter.
    #[cfg(target_arch = "wasm32")]
    let settings = Settings {
        stderr: false,
        file: None,
        forward: Some(Box::new(eframe::WebLogger::new(log::LevelFilter::Trace))),
    };
    if !logger::install(settings) {
        return;
    }
    logger::log_panics();
    // What a bug report says about this build (the core cannot know it).
    kangal_core::diag::set_info("git", env!("KANGAL_GIT_HASH"));
    // One line per run, whatever the filter, so runs can be told apart.
    logger::always(
        kangal_core::name::WORD,
        &format!(
            "{} ({}, commit {}) started on {}; log filter {}",
            kangal_core::version::display_name(),
            kangal_core::version::NUMBER,
            env!("KANGAL_GIT_HASH"),
            kangal_core::version::system(),
            logger::filter(),
        ),
    );
}

/// The log file, for a note that points to it (`None` on the web, where
/// the browser console holds the log).
pub fn file() -> Option<String> {
    logger::file()
}
