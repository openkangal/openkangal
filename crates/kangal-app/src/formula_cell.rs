// SPDX-License-Identifier: AGPL-3.0-or-later
//! The value cell of a dialog or settings row (docs/design/ parameters.md §4):
//! a number in the display units, a small f(x) button beside it that opens a
//! formula line under the row, and a row driven by a formula drawn as its
//! value with the f(x) mark instead of a drag field.
//!
//! Typing text that is not a number into the field (`=H*2`, `H + 5mm`) is a
//! formula: the cell hands it to `Session::set_field_formula`; a refusal is
//! shown under the row. The cell knows nothing about any command.

use super::App;
use crate::icons::accent;
use eframe::egui::{self, RichText};
use kangal_core::command::{Field, FieldValue};
use kangal_core::i18n::tr;
use kangal_core::params::ParamKind;
use std::cell::RefCell;

/// The formula line under one row, while it is open (presentation only).
#[derive(Default)]
pub(super) struct FormulaEdit {
    /// The grid and row it is open on.
    pub(super) at: Option<(String, &'static str)>,
    pub(super) text: String,
    /// Why the last formula of this row was refused.
    error: Option<String>,
    /// Give the line the keyboard once.
    focus: bool,
}

impl FormulaEdit {
    /// Whether the line is open on a row of grid `salt`.
    pub(super) fn is_on_grid(&self, salt: &str) -> bool {
        self.at.as_ref().is_some_and(|(s, _)| s == salt)
    }

    fn is_on(&self, salt: &str, key: &str) -> bool {
        self.at
            .as_ref()
            .is_some_and(|(s, k)| s == salt && *k == key)
    }
}

fn number_of(value: &FieldValue) -> f64 {
    match *value {
        FieldValue::Length(v) | FieldValue::Angle(v) | FieldValue::Number(v) => v,
        FieldValue::Integer { value, .. } => value as f64,
        _ => 0.0,
    }
}

impl App {
    /// The value cell of `field` (a Length, Angle, Number or Integer row):
    /// what changed by dragging or typing a number goes into `changes`; a
    /// formula goes to the session at once.
    /// Notes `id` as the dialog's first value field, if it is the first
    /// drawn while the dialog's rows are (dialog.rs, `dialog_typing`).
    fn note_first_value(&mut self, id: egui::Id) {
        let keys = &mut self.dialog_keys;
        if keys.noting_first && keys.first_value.is_none() {
            keys.first_value = Some(id);
        }
    }

    pub(super) fn value_cell(
        &mut self,
        ui: &mut egui::Ui,
        salt: &str,
        field: &Field,
        changes: &mut Vec<(&'static str, FieldValue)>,
    ) {
        let Some(kind) = ParamKind::of_field(&field.value) else {
            return;
        };
        let lang = self.session.lang;
        let format = self.session.number_format();
        let q = self
            .session
            .field_quantity(field)
            .unwrap_or(kind.quantity());
        let now = number_of(&field.value);
        let key = field.key;
        let driven = self.session.field_formula(key);
        let typed: RefCell<Option<String>> = RefCell::new(None);
        // A number that can be read in two ways: it is said how it was.
        let twofold: RefCell<Option<String>> = RefCell::new(None);
        let mut toggle = false;
        ui.vertical(|ui| {
            ui.horizontal(|ui| {
                match &driven {
                    Some(formula) => {
                        // The formula's value; not dragged until the formula
                        // is removed.
                        let text = format.text(q, number_of(&field.value));
                        ui.label(RichText::new(text).color(accent(ui.visuals().dark_mode)))
                            .on_hover_text(format!("= {formula}"));
                    }
                    None => {
                        // A number typed into the field is read in the
                        // display units (a unit may be written); any other
                        // text is taken as a formula.
                        // Its own text, left as it is, is the value and not
                        // the rounded one shown.
                        let read = |s: &str| match q == kind.quantity() {
                            true => format.parse_over(kind, s, now),
                            false => format.parse_quantity_over(q, s, now),
                        };
                        let parse = |s: &str| match read(s) {
                            Ok(v) if v == now => Some(format.to_display(q, now)),
                            Ok(v) => {
                                if format.style.two_ways(s).is_some() {
                                    *twofold.borrow_mut() = Some(s.to_owned());
                                }
                                Some(format.to_display(q, v))
                            }
                            Err(_) => {
                                *typed.borrow_mut() = Some(s.to_owned());
                                None
                            }
                        };
                        match field.value {
                            FieldValue::Integer {
                                mut value,
                                min,
                                max,
                            } => {
                                let drag = egui::DragValue::new(&mut value)
                                    .speed(0.1)
                                    .range(min..=max)
                                    .update_while_editing(false)
                                    .custom_parser(parse);
                                let resp = ui.add(drag);
                                self.note_first_value(resp.id);
                                if resp.changed() {
                                    changes.push((
                                        key,
                                        FieldValue::Integer {
                                            value: value.clamp(min, max),
                                            min,
                                            max,
                                        },
                                    ));
                                }
                            }
                            value => {
                                let mut shown = format.to_display(q, number_of(&value));
                                let drag = egui::DragValue::new(&mut shown)
                                    .speed(format.drag_step(q))
                                    .suffix(format.suffix(q))
                                    .custom_formatter(move |v, _| format.display_number(q, v))
                                    .update_while_editing(false)
                                    .custom_parser(parse);
                                let resp = ui.add(drag);
                                self.note_first_value(resp.id);
                                if resp.changed() {
                                    if let Some(v) = ParamKind::field_value(
                                        format.from_display(q, shown),
                                        &value,
                                    ) {
                                        changes.push((key, v));
                                    }
                                }
                            }
                        }
                    }
                }
                // The f(x) button on rows that can carry a formula (a
                // feature's number, a dimension); the others still take one
                // typed into the field.
                let open = self.formula_edit.is_on(salt, key);
                if driven.is_some() || self.session.field_takes_formula(key) {
                    let fx = egui::Button::new(RichText::new(tr(lang, "fx_mark")).small())
                        .selected(driven.is_some() || open);
                    if ui.add(fx).on_hover_text(tr(lang, "fx_edit")).clicked() {
                        toggle = true;
                    }
                }
            });
            if self.formula_edit.is_on(salt, key) {
                self.formula_line(ui, key, driven.is_some());
            }
        });
        if toggle {
            if self.formula_edit.is_on(salt, key) {
                self.formula_edit = FormulaEdit::default();
            } else {
                self.formula_edit = FormulaEdit {
                    at: Some((salt.to_owned(), key)),
                    text: driven.clone().unwrap_or_default(),
                    error: None,
                    focus: true,
                };
            }
        }
        if let Some(text) = twofold.into_inner() {
            self.session.tell_typed(&text);
        }
        if let Some(text) = typed.into_inner() {
            self.submit_formula(salt, key, &text);
        }
    }

    /// The formula line under row `key`: Enter applies, Esc closes.
    fn formula_line(&mut self, ui: &mut egui::Ui, key: &'static str, driven: bool) {
        let lang = self.session.lang;
        let mut text = std::mem::take(&mut self.formula_edit.text);
        let resp = ui.add(
            egui::TextEdit::singleline(&mut text)
                .hint_text(tr(lang, "fx_hint"))
                .desired_width(200.0)
                .font(egui::TextStyle::Monospace),
        );
        if std::mem::take(&mut self.formula_edit.focus) {
            resp.request_focus();
        }
        let esc = ui.input(|i| i.key_pressed(egui::Key::Escape)) && resp.lost_focus();
        // Enter applies; so does leaving the line with a new formula in it (a
        // click on OK, Enter taken by the dialog): typed text is never dropped
        // without a word.
        let typed = !text.trim().is_empty()
            && self.session.field_formula(key).as_deref() != Some(text.trim());
        let enter =
            resp.lost_focus() && !esc && (typed || ui.input(|i| i.key_pressed(egui::Key::Enter)));
        self.formula_edit.text = text.clone();
        if let Some(error) = &self.formula_edit.error {
            ui.label(
                RichText::new(error)
                    .small()
                    .color(crate::tree_icons::failed_text(ui.visuals().dark_mode)),
            );
        }
        let mut remove = false;
        if driven {
            remove = ui
                .button(RichText::new(tr(lang, "fx_remove")).small())
                .clicked();
        }
        if esc {
            self.formula_edit = FormulaEdit::default();
        } else if enter {
            let salt = self
                .formula_edit
                .at
                .as_ref()
                .map(|a| a.0.clone())
                .unwrap_or_default();
            self.submit_formula(&salt, key, &text);
        } else if remove {
            self.session.clear_field_formula(key);
            self.formula_edit = FormulaEdit::default();
        }
    }

    /// Opens the formula line under row `key` of grid `salt` with the
    /// keyboard in it (Edit formula on a dimension's menu).
    pub(super) fn open_formula_line(&mut self, salt: &str, key: &'static str) {
        let text = self.session.field_formula(key).unwrap_or_default();
        self.formula_edit = FormulaEdit {
            at: Some((salt.to_owned(), key)),
            text,
            error: None,
            focus: true,
        };
    }

    /// Hands a formula typed for row `key` to the session; a refusal stays
    /// shown under the row with the text kept.
    fn submit_formula(&mut self, salt: &str, key: &'static str, text: &str) {
        match self.session.set_field_formula(key, text) {
            Ok(()) => self.formula_edit = FormulaEdit::default(),
            Err(e) => {
                self.dialog_keys.refusals += 1;
                self.formula_edit = FormulaEdit {
                    at: Some((salt.to_owned(), key)),
                    text: text.to_owned(),
                    error: Some(e.text(self.session.lang)),
                    focus: true,
                };
            }
        }
    }
}
