// SPDX-License-Identifier: AGPL-3.0-or-later
//! The keyboard belongs to the running tool. With the keyboard in no field,
//! egui gives Tab to the first widget of the window, which is the File menu:
//! the digits typed next then steered the menus. While a tool waits for
//! values (the value bar) or a dialog is open, Tab goes there instead, and a
//! menu or ribbon button that had the keyboard when the tool started gives
//! it up. Nothing here knows any tool.

use super::App;
use eframe::egui::{self, Event, Key, TextEdit};

/// What the window remembers of it between frames.
#[derive(Default)]
pub(super) struct ToolKeyboard {
    /// A Tab taken before egui saw it, on its way to the tool; true for
    /// Shift+Tab.
    tab: Option<bool>,
    /// The command that ran in the last frame.
    running: Option<&'static str>,
}

impl App {
    /// Whether the value bar or a dialog waits for the keyboard, and nothing
    /// lies over them that takes it first.
    fn tool_waits(&self, ctx: &egui::Context) -> bool {
        let waits = !self.session.live_fields().is_empty() || self.session.dialog().is_some();
        waits
            && self.session.confirm.is_none()
            && !self.session.shortcut_capturing()
            && !self.artisan_canvas.takes_keys()
            && !egui::Popup::is_any_open(ctx)
    }

    /// Takes a Tab out of the input of this frame when the keyboard is
    /// nowhere and a tool waits for it: egui would move it to the menus.
    pub(super) fn take_tab(&mut self, ctx: &egui::Context, events: &mut Vec<Event>) {
        let tab = events.iter().position(|e| {
            matches!(e, Event::Key { key: Key::Tab, pressed: true, modifiers, .. }
                if !modifiers.ctrl && !modifiers.command && !modifiers.alt)
        });
        let Some(at) = tab else { return };
        if ctx.memory(|m| m.focused().is_some()) || !self.tool_waits(ctx) {
            return;
        }
        if let Event::Key { modifiers, .. } = events.remove(at) {
            self.tool_keyboard.tab = Some(modifiers.shift);
            ctx.request_repaint();
        }
    }

    /// Before the widgets are drawn: the keyboard goes where Tab sent it,
    /// and leaves a button outside the tool when the tool starts.
    pub(super) fn keyboard_to_tool(&mut self, ctx: &egui::Context) {
        let running = self.session.active_id();
        let started = running != self.tool_keyboard.running && running.is_some();
        self.tool_keyboard.running = running;
        if started && self.tool_waits(ctx) {
            if let Some(id) = ctx.memory(|m| m.focused()) {
                // A text field keeps it: it is being typed in.
                if TextEdit::load_state(ctx, id).is_none() {
                    ctx.memory_mut(|m| m.surrender_focus(id));
                }
            }
        }
        if let Some(back) = self.tool_keyboard.tab.take() {
            if self.session.live_fields().is_empty() {
                self.tab_into_dialog(back);
            } else {
                self.tab_into_bar(ctx, back);
            }
        }
    }
}
