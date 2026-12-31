// SPDX-License-Identifier: AGPL-3.0-or-later
//! The window tells the session how large it is and does what it is asked
//! (docs/design/interface-customize.md, "The window itself"). A page in a
//! browser is not ours to size.

use super::*;
use kangal_core::interface::program_window::{ProgramWindow, WindowOrder};

fn seen(ctx: &egui::Context) -> Option<ProgramWindow> {
    let pair = |v: egui::Vec2| [f64::from(v.x), f64::from(v.y)];
    ctx.input(|i| {
        let window = i.viewport();
        Some(ProgramWindow {
            size: pair(window.inner_rect?.size()),
            maximized: window.maximized.unwrap_or(false),
            screen: window.monitor_size.map(pair),
        })
    })
}

impl App {
    pub(super) fn program_window(&mut self, ctx: &egui::Context) {
        let interface = self.session.interface_mut();
        if !cfg!(target_arch = "wasm32") {
            interface.note_program_window(seen(ctx));
        }
        if let Some(order) = interface.take_window_order() {
            let send = |order| ctx.send_viewport_cmd(order);
            match order {
                WindowOrder::Size([w, h]) => {
                    send(egui::ViewportCommand::Maximized(false));
                    let size = egui::vec2(w as f32, h as f32);
                    send(egui::ViewportCommand::InnerSize(size));
                }
                WindowOrder::Maximized(on) => send(egui::ViewportCommand::Maximized(on)),
            }
        }
        if interface.take_close_tools() {
            self.macros.close();
            self.plugins.close();
            self.library.open = false;
        }
    }
}
