// SPDX-License-Identifier: AGPL-3.0-or-later
//! The settings window of the running tool: one small generic window for the
//! rows a drawing tool declares (`Session::tool_settings`): a family's modes
//! (Circle, Three Point Circle), Profile's segment type. It is drawn like a
//! command dialog (the same rows, `App::field_grid`) without OK / Cancel: a
//! change is `Session::set_field` and the tool goes on. The values of the step
//! (H, V, length, ...) are its last rows (`value_bar.rs`), so all of a tool is
//! in this one window.
//!
//! By default it sits in the top right corner of the 3D view, where command
//! dialogs open, clear of the work area; once the user moves it, its place
//! (relative to that corner) is kept as a preference. Rarely used rows are
//! in a closed "More" section. The key `workbench::MODE_CYCLE_KEY` moves the
//! first row on (`Session::cycle_mode`). It knows nothing about any tool.

use super::list_cell::list_cell;
use super::paged_dialog::row_label;
use super::wide_table;
use super::App;
use crate::icons::{self, accent};
use eframe::egui::{self, Id, Rect, RichText, Vec2};
use kangal_core::command::{Field, FieldValue};
use kangal_core::i18n::tr;
use kangal_core::workbench::MODE_CYCLE_KEY;

/// How high the report of a plugin stands in its dialog.
const REPORT_HEIGHT: f32 = 160.0;

/// The preference key of the window's place.
pub const PLACE_KEY: &str = "tool_settings_window";
/// Edge length of an icon choice button and of its icon.
const CHOICE_SIZE: f32 = 26.0;
/// The widest a read-only text row (a note saying why a feature cannot be
/// made) gets before it wraps, in a window that does not reserve its value
/// column (`field_grid`'s `value_width`).
const TEXT_WIDTH: f32 = 280.0;
/// The width a command dialog keeps for its value column from the start: a
/// note wraps and a selection box's name is shortened within it, so a pick
/// that fills a box or brings a note does not widen the dialog and move its
/// buttons under the mouse.
pub(super) const VALUE_WIDTH: f32 = 240.0;
const CHOICE_ICON: f32 = 20.0;
/// A selection box's name longer than this many characters may be
/// shortened: its whole name is its tooltip.
const SLOT_NAME_CHARS: usize = 24;
/// Text size of the window's title (smaller than a dialog's: a small window).
const TITLE_SIZE: f32 = 14.0;

/// Layout memory of the window (presentation only).
pub(super) struct SettingsWindow {
    /// Where the window was last frame (empty when it is not shown).
    pub rect: Rect,
    /// Where the user put it: its top right corner relative to the top right
    /// corner of the view. `None`: the default place.
    pub place: Option<Vec2>,
    /// The user is moving it (the button is down and it left its place).
    moving: bool,
}

impl Default for SettingsWindow {
    fn default() -> Self {
        SettingsWindow {
            rect: Rect::NOTHING,
            place: None,
            moving: false,
        }
    }
}

/// The grids of the settings window: its rows, and those under More.
const ROWS: &str = "tool_settings_rows";
const MORE_ROWS: &str = "tool_settings_more_rows";

impl SettingsWindow {
    /// The default place: where command dialogs open, left of the compass.
    fn default_place() -> Vec2 {
        egui::vec2(-super::DIALOG_RIGHT_MARGIN, 10.0)
    }

    /// The stored form: `{"version": 1, "right": -170, "top": 10}`.
    pub fn place_json(place: Vec2) -> String {
        serde_json::json!({"version": 1, "right": place.x, "top": place.y}).to_string()
    }

    /// Reads the stored form; anything unreadable gives the default place.
    pub fn place_from_json(text: &str) -> Option<Vec2> {
        let v: serde_json::Value = serde_json::from_str(text).ok()?;
        let x = v.get("right")?.as_f64()? as f32;
        let y = v.get("top")?.as_f64()? as f32;
        // No screen is so large; one that is no number is on none either.
        let on_screen = |v: f32| v.abs() <= 1.0e5;
        (on_screen(x) && on_screen(y)).then(|| egui::vec2(x, y))
    }
}

impl App {
    /// The menu of a measured value: copy it, or all of them.
    fn copy_menu(&mut self, resp: &egui::Response, key: &'static str) {
        let lang = self.session.lang;
        let mut text = None;
        resp.context_menu(|ui| {
            for (word, every) in [("value_copy", false), ("value_copy_exact", true)] {
                if ui.button(tr(lang, word)).clicked() {
                    text = self.session.value_to_copy(key, every);
                    ui.close();
                }
            }
            if ui.button(tr(lang, "value_copy_all")).clicked() {
                text = Some(self.session.values_to_copy());
                ui.close();
            }
        });
        if let Some(text) = text {
            self.session.copy_text(text);
        }
    }

    /// Draws the settings window of the running tool, if it has one, and
    /// passes on what the user changed.
    pub(super) fn tool_settings(&mut self, ctx: &egui::Context) {
        let values = !self.session.live_fields().is_empty();
        let settings = match self.session.tool_settings() {
            Some(settings) => settings,
            None if values => Default::default(),
            None => {
                self.settings.rect = Rect::NOTHING;
                self.bar.rect = Rect::NOTHING;
                return;
            }
        };
        let options = !settings.rows.is_empty() || !settings.more.is_empty();
        let lang = self.session.lang;
        let id = self.session.active_id().unwrap_or_default();
        let view = self.viewport.rect();
        let place = self
            .settings
            .place
            .unwrap_or_else(SettingsWindow::default_place);
        let cycles = matches!(
            settings.rows.first().map(|f| f.value),
            Some(FieldValue::Choice { options, .. }) if options.len() > 1
        );
        let mut changes: Vec<(&'static str, FieldValue)> = Vec::new();
        // `Circle Settings`: not the name of the tool's ribbon button.
        let title = format!("{} {}", tr(lang, id), tr(lang, "tool_settings_title"));
        // A small title, and the window at least as wide as it (an
        // auto-sized window would cut it to its rows' width).
        let font = egui::FontId::proportional(TITLE_SIZE);
        let title_width = ctx
            .fonts_mut(|f| f.layout_no_wrap(title.clone(), font, egui::Color32::WHITE))
            .size()
            .x;
        let shown = egui::Window::new(RichText::new(title).size(TITLE_SIZE))
            .id(Id::unique("tool_settings"))
            .collapsible(false)
            // As small as its rows (a fixed-size window is wider than needed).
            .auto_sized()
            // A small guess for the first, sizing frame: a large one would be
            // pushed inside the view and move the kept place.
            .default_size(egui::vec2(120.0, 60.0))
            .pivot(egui::Align2::RIGHT_TOP)
            .default_pos(view.right_top() + place)
            .constrain_to(view)
            .show(ctx, |ui| {
                ui.set_min_width(title_width + 8.0);
                if !settings.rows.is_empty() {
                    self.field_grid(ui, ROWS, &settings.rows, &mut changes, None);
                }
                if !settings.more.is_empty() {
                    self.more_section(ui, |app, ui| {
                        app.field_grid(ui, MORE_ROWS, &settings.more, &mut changes, None);
                    });
                }
                if cycles {
                    let hint = format!("{MODE_CYCLE_KEY}: {}", tr(lang, "tool_settings_cycle"));
                    ui.label(RichText::new(hint).small().weak());
                }
                if values && options {
                    ui.separator();
                }
                self.value_bar(ui);
            });
        let size = self.settings.rect.size();
        self.settings.rect = shown.as_ref().map_or(Rect::NOTHING, |s| s.response.rect);
        // Keep the place the user dragged it to, once the button is up again
        // (not a place the window was only pushed to by a smaller view).
        if let Some(shown) = shown {
            let now = shown.response.rect.right_top() - view.right_top();
            let down = ctx.input(|i| i.pointer.any_down());
            // A window whose rows just changed is no window being moved.
            let same = (shown.response.rect.size() - size).length() < 0.5;
            if down && same && (now - place).length() > 2.0 {
                self.settings.moving = true;
            } else if !down && self.settings.moving {
                self.settings.moving = false;
                self.settings.place = Some(now);
                self.prefs.set(PLACE_KEY, SettingsWindow::place_json(now));
            }
        }
        for (key, value) in changes {
            self.event(super::long_ops::Kind::Value, "", move |ws| {
                ws.set_field(key, value);
            });
        }
    }

    /// The rows of a command dialog or of a settings window, as a two-column
    /// grid (label, value); what the user changed goes into `changes`. With
    /// `value_width` the value column is that wide from the start and notes
    /// and box names stay within it (a command dialog, [`VALUE_WIDTH`]);
    /// without, the grid is as narrow as its rows (a small settings window).
    pub(super) fn field_grid(
        &mut self,
        ui: &mut egui::Ui,
        salt: &str,
        fields: &[Field],
        changes: &mut Vec<(&'static str, FieldValue)>,
        value_width: Option<f32>,
    ) {
        let lang = self.session.lang;
        let text_width = value_width.unwrap_or(TEXT_WIDTH);
        // In a tool's settings window a check box runs over both columns.
        let spans = [ROWS, MORE_ROWS].contains(&salt);
        if spans {
            super::settings_check::room(ui, lang, fields);
        }
        // Where the value column starts, as the first value drawn shows.
        let mut value_left: Option<f32> = None;
        // A row keeps the height the grid last gave it: other rows, another grid.
        let shape = |f: &Field| match f.value {
            FieldValue::List { rows, .. } => (f.key, rows),
            _ => (f.key, 0),
        };
        let shape: Vec<(&str, usize)> = fields.iter().map(shape).collect();
        egui::Grid::new((salt, shape))
            .num_columns(2)
            .spacing([12.0, 8.0])
            .show(ui, |ui| {
                for (at, field) in fields.iter().enumerate() {
                    if !has_row(field.value) {
                        continue;
                    }
                    // A row the command greys out (Command::field_enabled):
                    // shown, takes nothing.
                    if !self.session.field_enabled(field.key)
                        && !matches!(field.value, FieldValue::Button { .. })
                    {
                        let label = tr(lang, field.key);
                        match field.value {
                            FieldValue::Bool(v) if spans => {
                                ui.add_enabled_ui(false, |ui| ui.checkbox(&mut v.clone(), label));
                                ui.label("");
                            }
                            FieldValue::Bool(v) => {
                                ui.label("");
                                ui.add_enabled_ui(false, |ui| ui.checkbox(&mut v.clone(), label));
                            }
                            FieldValue::Slot { .. } => {
                                ui.add_enabled(false, egui::Label::new(label));
                                ui.add_enabled(
                                    false,
                                    egui::Button::new(tr(lang, "no_selection"))
                                        .min_size(egui::vec2(160.0, 0.0)),
                                );
                            }
                            ref value => {
                                ui.add_enabled(false, egui::Label::new(label));
                                let text = match *value {
                                    FieldValue::Choice { options, selected } => {
                                        tr(lang, options.get(selected).copied().unwrap_or(""))
                                            .to_owned()
                                    }
                                    FieldValue::Integer { value, .. } => value.to_string(),
                                    FieldValue::Edit => self.session.field_text(field.key),
                                    FieldValue::Text => {
                                        self.session.said(&self.session.field_text(field.key))
                                    }
                                    _ => self.session.value_text(value).unwrap_or_default(),
                                };
                                ui.add_enabled(false, egui::Label::new(text));
                            }
                        }
                        self.row_mark(ui, field.key, changes);
                        ui.end_row();
                        continue;
                    }
                    let help = self.session.row_help(field.key);
                    match field.value {
                        // A value: in the display units, with its f(x)
                        // button (formula_cell.rs).
                        FieldValue::Length(_)
                        | FieldValue::Angle(_)
                        | FieldValue::Number(_)
                        | FieldValue::Integer { .. } => {
                            row_label(ui, tr(lang, field.key), &help);
                            self.value_cell(ui, salt, field, changes);
                        }
                        FieldValue::Slider { .. } => {
                            row_label(ui, tr(lang, field.key), &help);
                            if let Some(v) = super::slider_cell::slider_cell(
                                ui,
                                field.value,
                                &self.session.number_format(),
                            ) {
                                changes.push((field.key, v));
                            }
                        }
                        FieldValue::Slot { filled, active } => {
                            // A selection box: picks in the view or tree fill
                            // the active one; clicking a box makes it active,
                            // clicking the active box again empties it.
                            row_label(ui, tr(lang, field.key), &help);
                            let name = filled.map_or_else(
                                || tr(lang, "no_selection").to_owned(),
                                |p| self.session.pick_name(&p),
                            );
                            // A long name is shortened (whole in its tooltip):
                            // the box keeps the dialog's width.
                            let long = name.chars().count() > SLOT_NAME_CHARS;
                            let resp = ui
                                .scope(|ui| {
                                    ui.set_max_width(text_width);
                                    ui.add(
                                        egui::Button::new(name.as_str())
                                            .selected(active)
                                            .truncate()
                                            .min_size(egui::vec2(160.0, 0.0)),
                                    )
                                })
                                .inner;
                            value_left.get_or_insert(resp.rect.left());
                            let resp = if long { resp.on_hover_text(name) } else { resp };
                            if resp.clicked() {
                                let filled = if active { None } else { filled };
                                changes.push((
                                    field.key,
                                    FieldValue::Slot {
                                        filled,
                                        active: true,
                                    },
                                ));
                            }
                            // Its context menu: a right-click makes it
                            // the active box and offers the absolute axes and
                            // origin planes it takes.
                            if resp.secondary_clicked() {
                                self.session.activate_slot(field.key);
                            }
                            resp.context_menu(|ui| {
                                let entries = self.session.slot_menu(field.key);
                                if entries.is_empty() {
                                    ui.label(tr(lang, "slot_menu_none"));
                                }
                                for entry in entries {
                                    if ui.button(tr(lang, entry.key())).clicked() {
                                        self.session.fill_slot(field.key, entry);
                                    }
                                }
                                // The neighbours of what the box holds.
                                let more = self.session.slot_neighbours(field.key);
                                if !more.is_empty() {
                                    ui.separator();
                                }
                                for id in more {
                                    if ui.button(tr(lang, id)).clicked() {
                                        self.session.run(id);
                                    }
                                }
                            });
                        }
                        FieldValue::Choice { options, selected }
                            if options.iter().all(|o| icons::has(o)) =>
                        {
                            row_label(ui, tr(lang, field.key), &help);
                            if let Some(i) = self.icon_choice(ui, field.key, options, selected) {
                                if i != selected {
                                    changes.push((
                                        field.key,
                                        FieldValue::Choice {
                                            options,
                                            selected: i,
                                        },
                                    ));
                                }
                            }
                        }
                        FieldValue::Choice { options, selected } => {
                            row_label(ui, tr(lang, field.key), &help);
                            let mut chosen = selected;
                            let current = options.get(selected).copied().unwrap_or("");
                            let combo = egui::ComboBox::from_id_salt(field.key)
                                .selected_text(tr(lang, current))
                                .width(160.0)
                                .show_ui(ui, |ui| {
                                    for (i, option) in options.iter().enumerate() {
                                        ui.selectable_value(&mut chosen, i, tr(lang, option));
                                    }
                                });
                            value_left.get_or_insert(combo.response.rect.left());
                            if chosen != selected {
                                changes.push((
                                    field.key,
                                    FieldValue::Choice {
                                        options,
                                        selected: chosen,
                                    },
                                ));
                            }
                        }
                        FieldValue::Info(text) => {
                            row_label(ui, tr(lang, field.key), &help);
                            ui.label(tr(lang, text));
                        }
                        FieldValue::Text => {
                            // Read-only text of the command (a file name, an id).
                            row_label(ui, tr(lang, field.key), &help);
                            let text = self.session.said(&self.session.field_text(field.key));
                            // A long note wraps: the dialog keeps its width.
                            // One of many lines scrolls in a place of its own.
                            let many = self.session.field_multiline(field.key);
                            let note = ui.scope(|ui| {
                                ui.set_max_width(text_width);
                                let label = egui::Label::new(text).selectable(true).wrap();
                                match many {
                                    true => {
                                        egui::ScrollArea::vertical()
                                            .id_salt(field.key)
                                            .max_height(REPORT_HEIGHT)
                                            .show(ui, |ui| ui.add(label));
                                    }
                                    false => {
                                        ui.add(label);
                                    }
                                }
                            });
                            value_left.get_or_insert(note.response.rect.left());
                        }
                        FieldValue::Reading { .. } | FieldValue::ReadingPoint { .. } => {
                            // Read-only measured values: selectable text.
                            row_label(ui, tr(lang, field.key), &help);
                            let text = self.session.value_text(&field.value).unwrap_or_default();
                            let resp = ui.add(egui::Label::new(text).selectable(true));
                            self.copy_menu(&resp, field.key);
                        }
                        FieldValue::Heading => {
                            // A section of the Options window: its name in
                            // strong text on a row of its own. A list of the
                            // same name right under it is the section: its
                            // name stands beside the list instead (one
                            // heading, no empty row).
                            if heads_list(fields, at, lang) {
                                continue;
                            }
                            ui.label(egui::RichText::new(tr(lang, field.key)).strong());
                            ui.label("");
                        }
                        FieldValue::Edit => {
                            // An editable text (a name): typed into a buffer
                            // kept while the box has focus, and reported when
                            // it loses it (Enter, a click elsewhere), so a
                            // half typed name is never checked.
                            row_label(ui, tr(lang, field.key), &help);
                            let buffer_id = egui::Id::unique(("field_edit", salt, field.key));
                            let current = self.session.field_text(field.key);
                            let mut text: String = ui
                                .data(|d| d.get_temp(buffer_id))
                                .unwrap_or_else(|| current.clone());
                            // A drawing text holds several lines: Enter
                            // starts a new one, a click elsewhere ends it.
                            let edit = if self.session.field_multiline(field.key) {
                                egui::TextEdit::multiline(&mut text).desired_rows(3)
                            } else {
                                egui::TextEdit::singleline(&mut text)
                            };
                            let resp = ui.add(edit.id(buffer_id.with("box")).desired_width(160.0));
                            // Rename opens Properties with the keyboard here.
                            if self.session.cx.field_focus == Some(field.key) {
                                self.session.cx.field_focus = None;
                                resp.request_focus();
                            }
                            if resp.has_focus() {
                                ui.data_mut(|d| d.insert_temp(buffer_id, text.clone()));
                            } else {
                                ui.data_mut(|d| d.remove_temp::<String>(buffer_id));
                            }
                            let live = self.session.live_text(field.key);
                            if live && resp.lost_focus() {
                                // Enter ends a search, not the dialog.
                                self.dialog_keys.refusals += 1;
                            }
                            if (live || resp.lost_focus()) && text != current {
                                let key = field.key;
                                self.event(super::long_ops::Kind::Value, "", move |ws| {
                                    ws.set_field_text(key, &text);
                                });
                            }
                        }
                        FieldValue::Count(n) => {
                            row_label(ui, tr(lang, field.key), &help);
                            ui.label(n.to_string());
                        }
                        FieldValue::Bool(mut v) => {
                            let label = tr(lang, field.key);
                            let resp = if spans {
                                super::settings_check::spanning(ui, field.key, &mut v, label)
                            } else {
                                ui.label("");
                                ui.checkbox(&mut v, label)
                            };
                            if !help.is_empty() {
                                resp.clone().on_hover_text(help);
                            }
                            if resp.changed() {
                                changes.push((field.key, FieldValue::Bool(v)));
                            }
                        }
                        FieldValue::Colour { .. } => {
                            // A swatch that opens the colour picker.
                            let label = tr(lang, field.key);
                            ui.label(label);
                            let id = egui::Id::unique(("colour_picker", salt, field.key));
                            if let Some(v) = super::colour_picker::colour_cell(
                                ui,
                                lang,
                                &mut self.recent_colours,
                                id,
                                label,
                                field.value,
                            ) {
                                changes.push((field.key, v));
                            }
                        }
                        FieldValue::Table { rows, selected } => {
                            row_label(ui, tr(lang, field.key), &help);
                            let room = wide_table::room(ui, self.viewport.rect().width());
                            ui.vertical(|ui| {
                                self.sheet_cell(ui, field.key, rows, selected, room, changes);
                            });
                        }
                        FieldValue::Chart => {
                            row_label(ui, tr(lang, field.key), &help);
                            self.chart_row(ui, field.key);
                        }
                        FieldValue::List { rows, selected } => {
                            // A list to choose a row from (Sketch Analysis).
                            // Under a heading of its own name it shows that
                            // name once, as the heading (Multi-sections'
                            // Sections).
                            let name = egui::RichText::new(tr(lang, field.key));
                            if at > 0 && heads_list(fields, at - 1, lang) {
                                ui.label(name.strong());
                            } else {
                                ui.label(name);
                            }
                            let room = wide_table::room(ui, self.viewport.rect().width());
                            let own = &self.session;
                            let chosen = list_cell(ui, own, field.key, rows, selected, room);
                            if chosen.is_some() {
                                let value = FieldValue::List {
                                    rows,
                                    selected: chosen,
                                };
                                changes.push((field.key, value));
                            }
                        }
                        FieldValue::Button { .. } => {
                            // Consecutive buttons share one row, drawn at the first.
                            let first = at == 0
                                || !matches!(fields[at - 1].value, FieldValue::Button { .. });
                            if !first {
                                continue;
                            }
                            ui.label("");
                            ui.horizontal_wrapped(|ui| {
                                for f in fields[at..]
                                    .iter()
                                    .take_while(|f| matches!(f.value, FieldValue::Button { .. }))
                                {
                                    let FieldValue::Button { enabled } = f.value else {
                                        continue;
                                    };
                                    let button = egui::Button::new(tr(lang, f.key));
                                    if ui.add_enabled(enabled, button).clicked() {
                                        changes.push((f.key, FieldValue::Button { enabled }));
                                    }
                                }
                            });
                        }
                    }
                    self.row_mark(ui, field.key, changes);
                    ui.end_row();
                }
                // The value column's width, kept from the start: the grid
                // reaches that far right (no extra row, no height).
                if let (Some(w), Some(left)) = (value_width, value_left) {
                    ui.expand_to_include_x(left + w);
                }
            });
    }

    /// A choice whose options are all commands with icons (a family's modes,
    /// Profile's segments), as a segmented row of icon buttons; returns the
    /// index clicked. A button's accessible name is the row's label and the
    /// option's name (`Mode: Three Point Circle`), so it is not taken for the
    /// ribbon button of the same command; its tooltip is the command's.
    fn icon_choice(
        &mut self,
        ui: &mut egui::Ui,
        row: &str,
        options: &'static [&'static str],
        selected: usize,
    ) -> Option<usize> {
        let lang = self.session.lang;
        let mut chosen = None;
        ui.horizontal(|ui| {
            // A segmented row: the buttons nearly touch.
            ui.spacing_mut().item_spacing.x = 1.0;
            for (i, &id) in options.iter().enumerate() {
                let on = i == selected;
                let label = format!("{}: {}", tr(lang, row), tr(lang, id));
                let size = egui::vec2(CHOICE_SIZE, CHOICE_SIZE);
                let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
                resp.widget_info(|| {
                    egui::WidgetInfo::selected(egui::Role::Button, true, on, &label)
                });
                let visuals = ui.style().interact_selectable(&resp, on);
                if on || resp.hovered() {
                    ui.painter().rect_filled(rect, 4.0, visuals.weak_bg_fill);
                }
                if on {
                    ui.painter().rect_stroke(
                        rect,
                        4.0,
                        egui::Stroke::new(1.0, accent(ui.visuals().dark_mode)),
                        egui::StrokeKind::Inside,
                    );
                }
                let fg = ui.visuals().text_color();
                icons::paint(id, ui.painter(), icons::inset(rect, CHOICE_ICON), fg, true);
                let resp = self.tool_tip(resp, id);
                if resp.clicked() {
                    chosen = Some(i);
                }
            }
        });
        chosen
    }
}

/// A choice of one option is no choice: no row (the state an agent reads
/// keeps it).
fn has_row(value: FieldValue) -> bool {
    !matches!(value, FieldValue::Choice { options, .. } if options.len() < 2)
}

/// Is row `at` a heading with a list of the same name right under it (the
/// list then carries the heading, `field_grid`)?
fn heads_list(fields: &[Field], at: usize, lang: kangal_core::i18n::Lang) -> bool {
    matches!(fields[at].value, FieldValue::Heading)
        && fields.get(at + 1).is_some_and(|next| {
            matches!(next.value, FieldValue::List { .. })
                && tr(lang, next.key) == tr(lang, fields[at].key)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_choice_with_one_option_has_no_row() {
        let choice = |options| {
            has_row(FieldValue::Choice {
                options,
                selected: 0,
            })
        };
        assert!(!choice(&["as_type_standard"]));
        assert!(choice(&["as_type_standard", "as_type_euler"]));
        assert!(has_row(FieldValue::Bool(false)));
    }

    #[test]
    fn a_stored_place_off_every_screen_is_the_default_one() {
        let kept = egui::vec2(-300.0, 40.0);
        let text = SettingsWindow::place_json(kept);
        assert_eq!(SettingsWindow::place_from_json(&text), Some(kept));
        for far in ["1e9", "-1e300", "null"] {
            let text = format!(r#"{{"version": 1, "right": -170, "top": {far}}}"#);
            assert_eq!(SettingsWindow::place_from_json(&text), None, "{far}");
        }
    }
}
