// SPDX-License-Identifier: AGPL-3.0-or-later
//! The drawer Analysis of the workbench switcher and the Start menu
//! (docs/design/study-map.md, "From the Start menu"): Study Map, then the
//! families of studies, from the same rows as the palette of the map. A
//! click on a family's name opens it below the name and closes the one that
//! was open, another click closes it; so the drawer fits on every screen.
//! A family longer than the screen leaves room for goes on in a column beside:
//! all its kinds are seen at once, and the names of the other families stay.
//! The one that was open is so again the next time. The palette of the map
//! (study_map/kinds.rs) has the same names of families.

use super::workbench_switcher::{MenuRow, ROW_HEIGHT};
use super::App;
use eframe::egui;
use kangal_core::i18n::tr;
use kangal_core::start_analysis::study_map_entry;
use kangal_core::study_map::KindRow;
use std::ops::Range;

/// Where the number of the open family is kept while the program runs.
const OPEN: &str = "analysis_drawer_open";

/// The families of `kinds` as ranges of it; they stand together in it.
pub(super) fn families(kinds: &[KindRow]) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut from = 0;
    for part in kinds.chunk_by(|a, b| a.family == b.family) {
        out.push(from..from + part.len());
        from += part.len();
    }
    out
}

/// Which family is open after a click on the name of `n`.
pub(super) fn pressed(open: Option<usize>, n: usize) -> Option<usize> {
    (open != Some(n)).then_some(n)
}

/// How many rows of the open family stand below each other on a screen
/// `height` high, beside `used` for what is above the families and `names` of
/// them.
fn rows_in_column(height: f32, used: f32, names: usize) -> usize {
    /// The frame of the menu and its distance from the edges of the screen.
    const AROUND: f32 = 32.0;
    let left = height - used - AROUND - names as f32 * ROW_HEIGHT;
    (left / ROW_HEIGHT).max(1.0) as usize
}

/// A family's name with an arrow, `width` wide; true when it was clicked.
pub(super) fn family_name(ui: &mut egui::Ui, name: &str, width: f32, open: bool) -> bool {
    let size = egui::vec2(width, ROW_HEIGHT);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, open, name));
    if resp.hovered() {
        let fill = ui.visuals().widgets.hovered.weak_bg_fill;
        ui.painter().rect_filled(rect, 3.0, fill);
    }
    let color = ui.visuals().strong_text_color();
    let middle = rect.left_center() + egui::vec2(12.0, 0.0);
    // Down when open, to the right when closed.
    let corners = if open {
        [(-4.0, -2.5), (4.0, -2.5), (0.0, 3.0)]
    } else {
        [(-2.5, -4.0), (3.0, 0.0), (-2.5, 4.0)]
    };
    ui.painter().add(egui::Shape::convex_polygon(
        corners.map(|(x, y)| middle + egui::vec2(x, y)).to_vec(),
        color,
        egui::Stroke::NONE,
    ));
    ui.painter().text(
        rect.left_center() + egui::vec2(24.0, 0.0),
        egui::Align2::LEFT_CENTER,
        name,
        egui::TextStyle::Small.resolve(ui.style()),
        color,
    );
    resp.clicked()
}

impl App {
    /// The contents of the drawer.
    pub(super) fn analysis_drawer(&mut self, ui: &mut egui::Ui) {
        let lang = self.session.lang;
        let Some(entry) = study_map_entry() else {
            return;
        };
        let row = self.session.start_row(entry);
        let map = MenuRow {
            icon: "ana_map",
            name: tr(lang, "ana_map"),
            current: row.current && self.session.shows_study_map(),
            enabled: row.enabled,
            tip: tr(lang, row.note.unwrap_or("map_row_tip")).to_owned(),
        };
        if map.show(ui) {
            self.session.start_study_map();
            ui.close();
        }
        ui.separator();
        let kinds = self.session.study_kinds();
        let widths = kinds.iter().map(|k| MenuRow::width_of(ui, k.name));
        let width = widths.fold(0.0, f32::max);
        ui.spacing_mut().item_spacing.y = 0.0;
        let id = egui::Id::unique(OPEN);
        // The first family to begin with: one sees what such a name holds.
        let open: Option<usize> = ui.data(|d| d.get_temp(id)).unwrap_or(Some(0));
        let families = families(&kinds);
        let screen = ui.ctx().content_rect().height();
        let column = rows_in_column(screen, ui.min_rect().height(), families.len());
        for (n, family) in families.into_iter().enumerate() {
            let kinds = &kinds[family];
            if family_name(ui, tr(lang, kinds[0].family.key()), width, open == Some(n)) {
                ui.data_mut(|d| d.insert_temp(id, pressed(open, n)));
            }
            if open == Some(n) && kinds.len() <= column {
                self.family_rows(ui, kinds, width, row.enabled);
            } else if open == Some(n) {
                ui.horizontal_top(|ui| {
                    for part in kinds.chunks(column) {
                        ui.vertical(|ui| self.family_rows(ui, part, width, row.enabled));
                    }
                });
            }
        }
    }

    /// The kinds of a family, `width` wide.
    fn family_rows(&mut self, ui: &mut egui::Ui, kinds: &[KindRow], width: f32, enabled: bool) {
        let lang = self.session.lang;
        for kind in kinds {
            let row = MenuRow {
                icon: kind.icon,
                name: kind.name,
                current: false,
                enabled,
                tip: kind.question.to_owned(),
            };
            if row.show_wide(ui, width) {
                if let Err(why) = self.session.start_study(kind.kind) {
                    self.session
                        .set_status_message(tr(lang, why).to_owned(), false);
                }
                ui.close();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_family_goes_on_beside_itself() {
        // 600 - 40 - 32 - 7 * 24 = 360: 15 rows of 24.
        assert_eq!(rows_in_column(600.0, 40.0, 7), 15);
        assert_eq!(rows_in_column(100.0, 40.0, 7), 1, "never none");
    }

    #[test]
    fn one_family_is_open_or_none() {
        assert_eq!(pressed(Some(0), 2), Some(2), "the other one closes");
        assert_eq!(pressed(Some(2), 2), None);
        assert_eq!(pressed(None, 1), Some(1));
    }
}
