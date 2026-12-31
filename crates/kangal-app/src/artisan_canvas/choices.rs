// SPDX-License-Identifier: AGPL-3.0-or-later
//! A setting of a block chosen from a list: a dimension, a study, a result
//! of it. A long list has a line to search in.

use super::*;
use kangal_core::artisan::engine::{Node, Value};
use kangal_core::artisan_report::Choice;

/// Lists longer than this have a line to search in.
const LONG: usize = 10;
/// The most entries drawn at once: the search finds the others.
const MOST_DRAWN: usize = 200;

/// The name of what `node` has chosen for `option`.
fn chosen(all: &[Choice], value: &Value, lang: Lang) -> String {
    let value = value.to_string();
    let own = all.iter().find(|c| c.value == value);
    match own {
        Some(c) => c.name.clone(),
        None if value.is_empty() => tr(lang, "graph_choose").to_owned(),
        None => tr(lang, "graph_not_there").to_owned(),
    }
}

/// The list; returns what was chosen from it.
pub(super) fn choice_row(
    ui: &mut egui::Ui,
    lang: Lang,
    node: &Node,
    option: &str,
    value: &Value,
    all: &[Choice],
    label: egui::Id,
) -> Option<Value> {
    let id = egui::Id::unique(("artisan_choice", node.id, option));
    let mut out = None;
    let shown = chosen(all, value, lang);
    let combo = egui::ComboBox::from_id_salt(id)
        .selected_text(&shown)
        .truncate()
        .show_ui(ui, |ui| {
            let mut words: String = ui.data_mut(|d| d.get_temp(id)).unwrap_or_default();
            if all.len() > LONG {
                let hint = tr(lang, "graph_search");
                ui.add(egui::TextEdit::singleline(&mut words).hint_text(hint));
                ui.data_mut(|d| d.insert_temp(id, words.clone()));
            }
            let words = words.to_lowercase();
            let fits = |c: &&Choice| {
                let name = c.name.to_lowercase();
                words.split_whitespace().all(|w| name.contains(w))
            };
            let mut fitting = all.iter().filter(fits);
            for c in fitting.by_ref().take(MOST_DRAWN) {
                if ui.selectable_label(c.name == shown, &c.name).clicked() {
                    out = Some(Value::Text(c.value.clone()));
                    ui.data_mut(|d| d.remove::<String>(id));
                    ui.close();
                }
            }
            if fitting.next().is_some() {
                ui.weak("\u{2026}");
            }
        });
    combo.response.labelled_by(label).on_hover_text(shown);
    out
}
