// SPDX-License-Identifier: AGPL-3.0-or-later
//! The workbench switcher at the left of the ribbon and the Start menu (ADR-0006).
//! Both are drawn from one table, `kangal_core::start_rows::start_menu`
//! (`workbench::START_MENU` and a row for every ribbon tab it does not name):
//! categories of rows, each a workbench and the tab it opens on. It is the only place
//! a workbench is chosen (the ribbon has no tab strip). The switcher shows the icon
//! and name of the row shown now (in the Sketcher, the Sketcher's) in capitals with a
//! down arrow; a click opens the drawers Design, Analysis, Manufacturing and
//! Electrical (coming soon), the current row checked, a row that cannot be chosen now
//! disabled with the reason as its tooltip. A choice goes to `Workspace::start`; what
//! it does (finish the sketch, open a new product) is the session's.

use super::{App, ARROW_SIZE, CHIP_PADDING, RIBBON_GAP, RIBBON_ICON};
use crate::icons::{self, accent};
use eframe::egui;
use kangal_core::i18n::tr;
use kangal_core::start_rows::start_menu;
use kangal_core::toolbar_custom::is_own;
use kangal_core::workbench::{workbench, StartCategory, StartEntry};

/// Height of a row of the switcher's list and of the Start menu.
pub(super) const ROW_HEIGHT: f32 = 24.0;
/// Size of a row's icon.
const ROW_ICON: f32 = 18.0;
/// Where a row's name begins: after the check and the icon.
const TEXT_LEFT: f32 = 6.0 + 14.0 + 6.0 + ROW_ICON + 8.0;
/// The narrowest list (the rows are as wide as the widest name).
const LIST_WIDTH: f32 = 200.0;

impl App {
    /// The i18n key of what the switcher shows: the Start menu row shown
    /// now, else the workbench (the Sketcher). It is also the icon's key.
    fn switcher_key(&self) -> &'static str {
        let own = self.session.ribbon_tab().filter(|t| is_own(t));
        own.or_else(|| self.session.start_shown().map(|e| e.name))
            .unwrap_or(workbench(self.session.cx.workbench).name)
    }

    /// The switcher's name, in capitals.
    fn switcher_name(&self) -> String {
        self.session.bar_title(self.switcher_key()).to_uppercase()
    }

    /// How wide the switcher is: its name with the arrow, or the icon.
    pub(super) fn switcher_width(&self, ui: &egui::Ui) -> f32 {
        let name = Self::text_width(ui, &self.switcher_name(), egui::TextStyle::Small);
        (name + 4.0 + ARROW_SIZE.x).max(RIBBON_ICON) + 2.0 * CHIP_PADDING
    }

    /// The switcher, `width` by `height` at the ui's cursor; a click opens
    /// the list of the Start menu's rows.
    pub(super) fn workbench_switcher(&mut self, ui: &mut egui::Ui, width: f32, height: f32) {
        let lang = self.session.lang;
        let key = self.switcher_key();
        let name = self.session.bar_title(key);
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::click());
        resp.widget_info(|| {
            // A button that opens a menu (not a combo box: the dialogs'
            // lists are the combo boxes of the window).
            let mut info =
                egui::WidgetInfo::labeled(egui::Role::Button, true, tr(lang, "wb_switcher"));
            info.current_text_value = Some(name.clone());
            info
        });
        let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&resp));
        let fill = if resp.hovered() || open {
            ui.visuals().widgets.hovered.weak_bg_fill
        } else {
            ui.visuals().widgets.inactive.weak_bg_fill
        };
        ui.painter().rect_filled(rect, 4.0, fill);
        // The icon over the name, the pair centred in the button.
        let text_height = 14.0;
        let top = rect.center().y - (RIBBON_ICON + RIBBON_GAP + text_height) / 2.0;
        let icon = egui::Rect::from_min_size(
            egui::pos2(rect.center().x - RIBBON_ICON / 2.0, top),
            egui::vec2(RIBBON_ICON, RIBBON_ICON),
        );
        let color = ui.visuals().strong_text_color();
        icons::paint(self.icon_of(key), ui.painter(), icon, color, true);
        let font = egui::TextStyle::Small.resolve(ui.style());
        let galley = ui
            .painter()
            .layout_no_wrap(self.switcher_name(), font, color);
        let line = galley.size().x + 4.0 + ARROW_SIZE.x;
        let y = icon.bottom() + RIBBON_GAP + text_height / 2.0;
        let left = rect.center().x - line / 2.0;
        ui.painter().galley(
            egui::pos2(left, y - galley.size().y / 2.0),
            galley.clone(),
            color,
        );
        let arrow = egui::Rect::from_center_size(
            egui::pos2(left + galley.size().x + 4.0 + ARROW_SIZE.x / 2.0, y),
            ARROW_SIZE,
        );
        ui.painter().add(egui::Shape::convex_polygon(
            vec![
                arrow.left_top(),
                arrow.right_top(),
                egui::pos2(arrow.center().x, arrow.bottom()),
            ],
            color,
            egui::Stroke::NONE,
        ));
        egui::Popup::menu(&resp).show(|ui| {
            self.start_menu(ui);
        });
        if !open {
            resp.on_hover_text(tr(lang, "wb_switcher_tip"));
        }
    }

    /// The drawers of the switcher and of the Start menu of the menu bar:
    /// Design (with the user's own tabs), Analysis (its kinds of study,
    /// analysis_drawer.rs), Manufacturing (its checks,
    /// manufacturing_drawer.rs), and what is announced, which cannot be
    /// opened yet.
    pub(super) fn start_menu(&mut self, ui: &mut egui::Ui) {
        let lang = self.session.lang;
        for (i, category) in start_menu().iter().enumerate() {
            let name = tr(lang, category.name);
            if category.entries.is_empty() {
                let soon = tr(lang, "start_coming_soon");
                ui.add_enabled(false, egui::Button::new(name).shortcut_text(soon));
                continue;
            }
            if category.name == "start_analysis" {
                // Its families open and close by clicks that leave it open.
                let stays = egui::containers::menu::MenuConfig::new()
                    .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
                egui::containers::menu::SubMenuButton::new(name)
                    .config(stays)
                    .ui(ui, |ui| self.analysis_drawer(ui));
                continue;
            }
            if category.name == "start_manufacturing" {
                ui.menu_button(name, |ui| self.manufacturing_drawer(ui));
                continue;
            }
            ui.menu_button(name, |ui| {
                self.start_category(ui, category);
                if i == 0 {
                    self.own_tab_rows(ui);
                }
            });
        }
    }

    /// The user's own tabs of this workbench, after a line.
    fn own_tab_rows(&mut self, ui: &mut egui::Ui) {
        let rows = self.session.own_tab_rows();
        if !rows.is_empty() {
            ui.separator();
        }
        for row in &rows {
            self.start_row(ui, row);
        }
    }

    /// The icon of a row; a tab of the user has its workbench's.
    fn icon_of(&self, key: &'static str) -> &'static str {
        let own = is_own(key).then(|| workbench(self.session.cx.workbench).name);
        own.unwrap_or(key)
    }

    /// The rows of `category`.
    fn start_category(&mut self, ui: &mut egui::Ui, category: &StartCategory) {
        for entry in category.entries {
            self.start_row(ui, entry);
        }
    }

    /// One row; the session's note as its tooltip (why it is disabled, or
    /// what it does).
    pub(super) fn start_row(&mut self, ui: &mut egui::Ui, entry: &StartEntry) {
        let lang = self.session.lang;
        let row = self.session.start_row(entry);
        let name = self.session.bar_title(entry.name);
        let row = MenuRow {
            icon: self.icon_of(entry.name),
            name: &name,
            current: row.current,
            enabled: row.enabled,
            tip: row.note.map_or("", |note| tr(lang, note)).to_owned(),
        };
        if row.show(ui) {
            self.session.start(entry);
            ui.close();
        }
    }
}

/// A row of a drawer: a check for the current one, the icon, the name.
pub(super) struct MenuRow<'a> {
    pub(super) icon: &'static str,
    pub(super) name: &'a str,
    pub(super) current: bool,
    pub(super) enabled: bool,
    /// The tooltip; empty: none.
    pub(super) tip: String,
}

impl MenuRow<'_> {
    /// How wide a row named `name` is.
    pub(super) fn width_of(ui: &egui::Ui, name: &str) -> f32 {
        let text = App::text_width(ui, name, egui::TextStyle::Body);
        (TEXT_LEFT + text + 12.0).max(LIST_WIDTH)
    }

    /// Draws it; true when it was clicked.
    pub(super) fn show(&self, ui: &mut egui::Ui) -> bool {
        let width = Self::width_of(ui, self.name);
        self.show_wide(ui, width)
    }

    /// The same, `width` wide.
    pub(super) fn show_wide(&self, ui: &mut egui::Ui, width: f32) -> bool {
        let font = egui::TextStyle::Body.resolve(ui.style());
        let galley =
            ui.painter()
                .layout_no_wrap(self.name.to_owned(), font, ui.visuals().text_color());
        let sense = if self.enabled {
            egui::Sense::click()
        } else {
            egui::Sense::hover()
        };
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, ROW_HEIGHT), sense);
        resp.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::Role::MenuItemRadio,
                self.enabled,
                self.current,
                self.name,
            )
        });
        if self.enabled && resp.hovered() {
            let fill = ui.visuals().widgets.hovered.weak_bg_fill;
            ui.painter().rect_filled(rect, 3.0, fill);
        }
        let color = if self.enabled {
            ui.visuals().text_color()
        } else {
            ui.visuals().weak_text_color()
        };
        if self.current {
            let at =
                |x: f32, y: f32| rect.left_center() + egui::vec2(6.0 + 14.0 * x, 14.0 * (y - 0.5));
            ui.painter().add(egui::Shape::line(
                vec![at(0.1, 0.5), at(0.4, 0.8), at(0.9, 0.2)],
                egui::Stroke::new(2.0, accent(ui.visuals().dark_mode)),
            ));
        }
        let icon = egui::Rect::from_center_size(
            rect.left_center() + egui::vec2(6.0 + 14.0 + 6.0 + ROW_ICON / 2.0, 0.0),
            egui::vec2(ROW_ICON, ROW_ICON),
        );
        icons::paint(self.icon, ui.painter(), icon, color, self.enabled);
        ui.painter().galley(
            egui::pos2(
                rect.left() + TEXT_LEFT,
                rect.center().y - galley.size().y / 2.0,
            ),
            galley,
            color,
        );
        let clicked = self.enabled && resp.clicked();
        if !self.tip.is_empty() {
            resp.on_hover_text(&self.tip);
        }
        clicked
    }
}
