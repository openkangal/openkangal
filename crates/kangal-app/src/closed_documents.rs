// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the window gives back when a document closes: the bodies it kept for
//! drawing, and the results the program kept of computing them.

use super::App;

impl App {
    /// Notices that documents closed since the last frame. `another`: the
    /// view shows another document now, or none.
    pub(super) fn let_go_of_closed(&mut self, another: bool) {
        let open = self.session.documents().len();
        let before = std::mem::replace(&mut self.doc_views.open, open);
        if open >= before {
            return;
        }
        self.viewport.let_go_of_closed(another);
        let computed = move || kangal_core::let_go::computed(open == 0);
        // Gigabytes in small pieces take seconds to give back.
        #[cfg(not(target_arch = "wasm32"))]
        {
            let name = std::thread::Builder::new().name("let go".into());
            if let Err(e) = name.spawn(computed) {
                log::warn!("no thread to give memory back: {e}");
            }
        }
        #[cfg(target_arch = "wasm32")]
        computed();
    }
}
