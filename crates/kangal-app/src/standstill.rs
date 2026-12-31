// SPDX-License-Identifier: AGPL-3.0-or-later
//! Frames that held the window's thread for long are told in the log.
//!
//! Decision: what a person does goes to the worker (long_ops.rs), but for
//! clicks into the view, whose result the same frame shows. Should one of them
//! take long after all, the log names the command, and it can be sent the
//! other way.

/// Longer than this (ms) is seen as a window that stands still.
const LONG: f64 = 500.0;

pub(super) struct Standstill {
    since: Option<f64>,
    command: Option<&'static str>,
}

/// Watches the frame until the guard is dropped; `command` runs in it.
pub(super) fn watch(command: Option<&'static str>) -> Standstill {
    let since = kangal_core::platform::now_ms();
    Standstill { since, command }
}

impl Drop for Standstill {
    fn drop(&mut self) {
        let took = (self.since.zip(kangal_core::platform::now_ms())).map(|(a, b)| b - a);
        if let Some(took) = took.filter(|t| *t > LONG) {
            let command = self.command.unwrap_or("none");
            log::warn!("the window stood still for {took:.0} ms (command: {command})");
        }
    }
}
