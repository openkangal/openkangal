// SPDX-License-Identifier: AGPL-3.0-or-later
//! Key presses as `Stroke`s for the session, which knows what they run
//! (docs/design/shortcuts.md): one key, or two one after the other.

use super::App;
use eframe::egui;
use kangal_core::session_shortcut_keys::KeyPress;
use kangal_core::shortcuts::Stroke;
use std::time::Duration;

/// The key combinations pressed in this frame, each with whether it is only a
/// repeat of a key held down.
///
/// The desktop window system turns Ctrl+X / Ctrl+C / Ctrl+V (and Ctrl+Insert,
/// Shift+Insert, Shift+Delete, the Cut / Copy / Paste keys) into clipboard
/// events instead of key presses (Paste only when the system clipboard holds
/// something): they stand for Ctrl+X / Ctrl+C / Ctrl+V here, so the shortcuts
/// reach the same commands as the Edit menu. A browser sends both the key and
/// the clipboard event: the key is taken once.
pub(super) fn pressed(ctx: &egui::Context) -> Vec<(Stroke, bool)> {
    ctx.input(|i| {
        let mut keys: Vec<(Stroke, bool)> = i
            .events
            .iter()
            .filter_map(|e| match e {
                egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    repeat,
                    ..
                } => Stroke::from_key(
                    modifiers.command,
                    modifiers.shift,
                    modifiers.alt,
                    key.name(),
                )
                .map(|s| (s, *repeat)),
                _ => None,
            })
            .collect();
        for e in &i.events {
            let key = match e {
                egui::Event::Cut => "X",
                egui::Event::Copy => "C",
                egui::Event::Paste(_) | egui::Event::PasteImage(_) => "V",
                _ => continue,
            };
            if let Some(s) = Stroke::from_key(true, false, false, key) {
                if keys.iter().all(|(k, _)| *k != s) {
                    keys.push((s, false));
                }
            }
        }
        keys
    })
}

impl App {
    /// While the editor waits for keys every key goes to it (Esc stops the
    /// wait); true when the keyboard was taken.
    pub(super) fn shortcut_capture(&mut self, ctx: &egui::Context) -> bool {
        if !self.session.shortcut_capturing() {
            return false;
        }
        self.session.end_shortcut_wait();
        let Some(editor) = self.session.shortcut_editor_mut() else {
            return true;
        };
        for (s, repeat) in pressed(ctx) {
            // The first of two keys held down is not the second one.
            if repeat && editor.first.is_some() {
                continue;
            }
            if s.key == "Escape" && !s.ctrl && !s.shift && !s.alt {
                editor.stop_capture();
                self.shortcut_ui.esc_used = true;
            } else {
                editor.record(s);
            }
            if !editor.capturing {
                break;
            }
        }
        true
    }

    /// Runs the commands of the keys pressed in this frame, of `among` only
    /// when it names some. `typing`: digits belong to a value field.
    pub(super) fn run_shortcuts(
        &mut self,
        ctx: &egui::Context,
        typing: bool,
        among: &'static [&'static str],
    ) {
        let now = ctx.input(|i| i.time);
        if ctx.input(|i| i.pointer.any_pressed()) {
            self.session.end_shortcut_wait();
        }
        for (s, repeat) in pressed(ctx) {
            let waits = self.session.shortcut_wait_until(now).is_some();
            // The first key held down is no second key.
            if waits && repeat {
                continue;
            }
            if typing && s.is_number_key() {
                self.session.end_shortcut_wait();
                continue;
            }
            if let KeyPress::Runs(id) = self.session.press_key(s, now, among) {
                self.run_command(id);
            }
        }
        if let Some(left) = self.session.shortcut_wait_until(now) {
            ctx.request_repaint_after(Duration::from_secs_f64(left));
        }
    }
}
