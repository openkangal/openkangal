// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a file of shortcuts would change, shown in the shortcut editor before
//! it is taken (`shortcuts::Loading`).

use eframe::egui::{self, RichText};
use kangal_core::i18n::tr;
use kangal_core::session::Session;
use kangal_core::shortcuts::{label, Loading, Shortcut, Why};

/// Draws it; the answer when the user gave one (true: take it).
pub(super) fn show(ui: &mut egui::Ui, session: &Session, loading: &Loading) -> Option<bool> {
    let lang = session.lang;
    let name_of = |id: &str| session.command_name(id).trim_end_matches("...").to_owned();
    let keys = |list: &[Shortcut]| match list {
        [] => tr(lang, "sc_none").to_owned(),
        list => label(list),
    };
    ui.label(tr(lang, "sc_file_about").replace("{}", &loading.name));
    egui::ScrollArea::vertical()
        .id_salt("shortcut_file")
        .auto_shrink([false, false])
        .max_height((ui.available_height() - 40.0).max(120.0))
        .show(ui, |ui| {
            ui.label(RichText::new(tr(lang, "sc_file_changes")).strong());
            if loading.changes.is_empty() {
                ui.weak(tr(lang, "sc_file_no_changes"));
            }
            for c in &loading.changes {
                // The bundled font has no arrow to the right.
                ui.label(format!(
                    "{}: {} › {}",
                    name_of(c.command),
                    keys(&c.before),
                    keys(&c.after)
                ));
            }
            if loading.left.is_empty() {
                return;
            }
            ui.add_space(6.0);
            ui.label(RichText::new(tr(lang, "sc_file_left")).strong());
            for l in &loading.left {
                let why = match l.why {
                    Why::Reserved(key) => tr(lang, key).to_owned(),
                    Why::Taken(by) => tr(lang, "sc_file_taken").replace("{}", &name_of(by)),
                    Why::Unknown => tr(lang, "sc_file_unknown").to_owned(),
                };
                ui.label(format!(
                    "{}: {} \u{2013} {why}",
                    name_of(&l.command),
                    l.shortcut
                ));
            }
        });
    ui.separator();
    ui.horizontal(|ui| {
        let take = ui.button(tr(lang, "sc_file_take")).clicked();
        let leave = ui.button(tr(lang, "sc_file_leave")).clicked();
        (take || leave).then_some(take)
    })
    .inner
}
