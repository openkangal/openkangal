// SPDX-License-Identifier: AGPL-3.0-or-later
//! Full Screen (docs/design/view-display.md, "Full screen"): the 3D view
//! alone. Commands, dialogs, the tree and the shortcuts work on.

use super::*;

impl App {
    /// Whether the bars are left out; tells the window when that changes.
    /// In a browser only the bars go: the page is not ours to enlarge.
    pub(super) fn full_screen(&mut self, ctx: &egui::Context) -> bool {
        let on = self.session.cx.view.full_screen;
        if on != self.full {
            self.full = on;
            if !cfg!(target_arch = "wasm32") {
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(on));
            }
        }
        on
    }

    /// Esc with nothing running leaves the full screen; says whether it did.
    pub(super) fn leave_full_screen(&mut self) -> bool {
        let leaves = self.session.cx.view.full_screen && self.session.active_id().is_none();
        if leaves {
            self.session.cx.view.full_screen = false;
        }
        leaves
    }
}
