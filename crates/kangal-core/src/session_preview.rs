// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Preview button of command dialogs (the OK / Cancel / Preview
//! footer) and the option Live preview (Options > General,
//! docs/design/options.md).
//!
//! With live preview on (the default) the preview of the running command
//! follows every change of its rows, as it always did, and Preview only
//! refreshes. With it off a dialog shows no preview until Preview is pressed;
//! a change of any row hides the shown preview again (it is stale) until
//! Preview is pressed again. OK always computes the result, whatever was
//! previewed.
//!
//! The command still computes its result on every change (`Command::sync`):
//! the gate decides what the view shows, not what is computed.

use crate::command::Field;
use crate::session::Session;
use crate::workspace::Workspace;
use kangal_kernel::geom::Mesh;

/// What the gate remembers between refreshes (presentation of the preview
/// only; never stored).
#[derive(Default)]
pub(crate) struct PreviewGate {
    /// Preview was pressed: show the preview of the next refresh.
    asked: bool,
    /// The dialog rows the shown preview was asked for; `None`: nothing
    /// asked since the dialog opened or since its rows last changed.
    rows: Option<Vec<Field>>,
    /// The command has a preview the gate does not show.
    held_back: bool,
}

impl Session {
    /// Preview was pressed in the open dialog: the preview of the current
    /// values is shown (with live preview on it is shown anyway; the view is
    /// refreshed and nothing is reframed again).
    pub fn preview_now(&mut self) {
        self.finish_preview();
        if self.dialog().is_none() {
            return;
        }
        self.preview_gate.asked = true;
        self.refresh();
    }

    /// Whether the dialog's preview waits for Preview: live preview is off
    /// and the command has a result for the current values that is not
    /// shown (never shown, or its rows changed since). Front ends mark the
    /// Preview button with it.
    pub fn preview_waiting(&self) -> bool {
        self.preview_gate.held_back
    }

    /// Whether the preview follows every change (Options > General > Live
    /// preview).
    pub fn live_preview(&self) -> bool {
        self.cx.options.live_preview
    }

    /// Is a preview of the rows of now to be shown, or is it not worth
    /// computing yet? `slow`: the last one took long; then it waits for
    /// Preview, unless it is computed beside the window.
    pub(crate) fn wants_preview(&self, slow: bool) -> bool {
        let gate = &self.preview_gate;
        if gate.asked {
            return true;
        }
        if self.cx.options.live_preview {
            return !slow || self.previews_later || crate::progress::current().is_some();
        }
        gate.rows.is_some() && gate.rows == self.dialog()
    }

    /// The preview to show, out of the one the command computed for this
    /// refresh (`refresh` calls it).
    pub(crate) fn gate_preview(&mut self, computed: Option<Mesh>) -> Option<Mesh> {
        let rows = self.dialog();
        // Without a dialog there is no Preview button: nothing is held back.
        if self.cx.options.live_preview || rows.is_none() {
            self.preview_gate = PreviewGate::default();
            return computed;
        }
        let gate = &mut self.preview_gate;
        if std::mem::take(&mut gate.asked) {
            gate.rows = rows;
        } else if gate.rows.is_some() && gate.rows != rows {
            // A row changed: the shown preview no longer stands for them.
            gate.rows = None;
        }
        let shown = gate.rows.is_some();
        gate.held_back = !shown && computed.is_some();
        computed.filter(|_| shown)
    }
}

impl Workspace {
    /// Previews wait for [`Session::finish_preview`] from now on, in every
    /// open document, or are part of the event again
    /// (docs/design/long-operations.md).
    pub fn set_previews_later(&mut self, later: bool) {
        for session in self.sessions_mut() {
            session.previews_later = later;
        }
    }
}
