// SPDX-License-Identifier: AGPL-3.0-or-later
//! The refinements of the parameter selected in the Formula dialog, under
//! More (docs/design/general-options.md, "Parameters"): its smallest and
//! greatest value, its allowed values, a comment, its place in the list,
//! and its formula at rest.

use super::FormulaCommand;
use crate::command::{more_heading, Cx, Field, FieldValue, ListRow};
use crate::params::limits::ParamLimits;
use crate::params::value::Held;
use crate::params::{ParamError, ParamId, ParamKind, ParamRef};

const MIN: &str = "f_fx_min";
const MAX: &str = "f_fx_max";
const VALUES: &str = "f_fx_values";
/// The allowed values to choose from.
pub(super) const CHOICE: &str = "f_fx_choice";
const COMMENT: &str = "f_fx_comment";
const UP: &str = "f_fx_up";
const DOWN: &str = "f_fx_down";
const ACTIVE: &str = "f_fx_active";
/// The name of the formula, as the tree shows it under Relations.
const RELATION: &str = "f_fx_relation";
const LOCKED: &str = "f_fx_locked";
/// The words a choice is out of, separated by semicolons.
const OPTIONS: &str = "f_fx_options";
/// On top of the lists.
const SHOWN: &str = "f_fx_shown";
const FOLDER: &str = "f_fx_folder";

/// What the rows show of the selected parameter, read at every sync.
#[derive(Default)]
pub(super) struct Details {
    user: Option<ParamId>,
    kind: ParamKind,
    /// What a text or a choice holds, and the words it is out of.
    held: String,
    options: Vec<String>,
    shown: bool,
    folder: String,
    limits: ParamLimits,
    value: f64,
    min: String,
    max: String,
    values: Vec<String>,
    comment: String,
    /// The place among the user parameters and how many there are.
    place: (usize, usize),
    /// Whether its formula, if it has one, works.
    active: Option<bool>,
    /// The formula that drives it, and its name.
    relation: Option<(ParamId, String)>,
}

impl Details {
    pub(super) fn read(cx: &Cx, selected: Option<&ParamRef>) -> Details {
        let Some(target) = selected else {
            return Details::default();
        };
        let table = &cx.doc.state.parameters;
        let active = table.relation_of(target).map(|r| !r.deactivated);
        let relation = table.relation_of(target).map(|r| (r.id, r.name.clone()));
        let ParamRef::User(id) = target else {
            return Details {
                active,
                relation,
                ..Default::default()
            };
        };
        let Some(at) = table.user.iter().position(|p| p.id == *id) else {
            return Details::default();
        };
        let p = &table.user[at];
        let format = cx.options.number_format();
        let text = |v: f64| format.param_text(p.kind, v);
        Details {
            user: Some(*id),
            value: p.value,
            kind: p.kind,
            held: p.text.clone(),
            options: p.options.clone(),
            shown: p.shown,
            folder: p.folder.clone(),
            min: p.limits.min.map(text).unwrap_or_default(),
            max: p.limits.max.map(text).unwrap_or_default(),
            values: p.limits.values.iter().map(|v| text(*v)).collect(),
            limits: p.limits.clone(),
            comment: p.comment.clone(),
            place: (at, table.user.len()),
            active,
            relation,
        }
    }

    /// The allowed values, to choose from beside the Value row.
    pub(super) fn choice_row(&self) -> Option<Field> {
        if self.kind == ParamKind::Choice {
            let is_free = !self.options.is_empty() && self.active != Some(true);
            return is_free.then(|| Field {
                key: CHOICE,
                value: FieldValue::List {
                    rows: self.options.len(),
                    selected: self.options.iter().position(|o| *o == self.held),
                },
            });
        }
        let values = &self.limits.values;
        (!values.is_empty() && self.active != Some(true)).then(|| Field {
            key: CHOICE,
            value: FieldValue::List {
                rows: values.len(),
                selected: values.iter().position(|v| (v - self.value).abs() < 1e-9),
            },
        })
    }

    /// The words of a choice, to change them.
    pub(super) fn options_row(&self) -> Option<Field> {
        (self.kind == ParamKind::Choice && self.user.is_some()).then_some(Field {
            key: OPTIONS,
            value: FieldValue::Edit,
        })
    }

    pub(super) fn rows(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let mut rows = vec![more_heading()];
        if let Some(on) = self.active {
            rows.push(row(RELATION, FieldValue::Edit));
            rows.push(row(ACTIVE, FieldValue::Bool(on)));
        }
        if self.user.is_some() {
            let (at, all) = self.place;
            rows.push(row(LOCKED, FieldValue::Bool(self.limits.locked)));
            if self.kind.is_number() {
                rows.extend([MIN, MAX, VALUES].map(|key| row(key, FieldValue::Edit)));
            }
            rows.extend([
                row(SHOWN, FieldValue::Bool(self.shown)),
                row(FOLDER, FieldValue::Edit),
                row(COMMENT, FieldValue::Edit),
                row(UP, FieldValue::Button { enabled: at > 0 }),
                row(
                    DOWN,
                    FieldValue::Button {
                        enabled: at + 1 < all,
                    },
                ),
            ]);
        }
        if rows.len() == 1 {
            rows.clear();
        }
        rows
    }

    pub(super) fn text(&self, key: &str) -> Option<String> {
        Some(match key {
            MIN => self.min.clone(),
            MAX => self.max.clone(),
            VALUES => self.values.join("; "),
            OPTIONS => self.options.join("; "),
            FOLDER => self.folder.clone(),
            COMMENT => self.comment.clone(),
            RELATION => (self.relation.as_ref()).map_or_else(String::new, |(_, text)| text.clone()),
            _ => return None,
        })
    }

    pub(super) fn list(&self) -> Vec<ListRow> {
        let row = |text: &String| ListRow {
            key: "",
            items: Vec::new(),
            text: Some(text.clone()),
        };
        match self.kind {
            ParamKind::Choice => self.options.iter().map(row).collect(),
            _ => self.values.iter().map(row).collect(),
        }
    }
}

impl FormulaCommand {
    /// A text typed into one of the rows; false: it is none of them.
    pub(super) fn set_detail(&mut self, cx: &mut Cx, key: &str, text: &str) -> bool {
        if key == RELATION {
            if let Some((id, _)) = self.details.relation {
                self.change(cx, |doc| doc.rename_param(id, text));
            }
            return true;
        }
        if ![MIN, MAX, VALUES, COMMENT, OPTIONS, FOLDER].contains(&key) {
            return false;
        }
        let Some(ParamRef::User(id)) = self.selected.clone() else {
            return true;
        };
        if key == COMMENT {
            self.change(cx, |doc| doc.set_param_comment(id, text));
            return true;
        }
        if key == FOLDER {
            self.change(cx, |doc| doc.set_param_folder(id, text));
            return true;
        }
        if key == OPTIONS {
            let words = text.split([';', '\n']).map(str::to_owned).collect();
            self.change(cx, |doc| doc.set_param_options(id, words));
            return true;
        }
        let Some(kind) = cx.doc.state.parameters.user(id).map(|p| p.kind) else {
            return true;
        };
        let format = cx.options.number_format();
        let numbers: Result<Vec<f64>, ParamError> = text
            .split([';', '\n'])
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map(|t| format.parse(kind, t).map_err(ParamError::from))
            .collect();
        let numbers = match numbers {
            Ok(n) => n,
            Err(e) => {
                self.message = Some(e);
                return true;
            }
        };
        let mut limits = self.details.limits.clone();
        match key {
            MIN => limits.min = numbers.first().copied(),
            MAX => limits.max = numbers.first().copied(),
            _ => limits.values = numbers,
        }
        self.change(cx, |doc| doc.set_param_limits(id, limits));
        true
    }

    /// An allowed value chosen in the list.
    pub(super) fn choose_value(&mut self, cx: &mut Cx, row: Option<usize>) {
        if self.details.kind == ParamKind::Choice {
            let chosen = row.and_then(|r| self.details.options.get(r)).cloned();
            if let (Some(word), Some(target)) = (chosen, self.selected.clone()) {
                self.change(cx, |doc| doc.set_param_held(&target, &Held::Choice(word)));
            }
            return;
        }
        let value = row.and_then(|r| self.details.limits.values.get(r)).copied();
        if let (Some(v), Some(target)) = (value, self.selected.clone()) {
            self.change(cx, |doc| doc.set_param_value(&target, v));
        }
    }

    /// Words typed for a text or a choice: the words themselves, or after `=`
    /// a formula. `None`: the parameter holds a number or yes and no.
    pub(super) fn type_words(
        &mut self,
        cx: &mut Cx,
        target: &ParamRef,
        text: &str,
    ) -> Option<Result<(), ParamError>> {
        let kind = cx.doc.param_value(target)?.1;
        if !kind.is_words() {
            return None;
        }
        match text.trim().strip_prefix('=') {
            Some(formula) => self.change(cx, |doc| doc.set_formula(target, formula).map(|_| ())),
            None => {
                let held = Held::of(kind, 0.0, text.trim());
                self.change(cx, |doc| doc.set_param_held(target, &held));
            }
        }
        Some(self.message.clone().map_or(Ok(()), Err))
    }

    /// Move Up, Move Down.
    pub(super) fn press_detail(&mut self, cx: &mut Cx, key: &str) {
        if let (UP | DOWN, Some(id)) = (key, self.details.user) {
            self.change(cx, |doc| {
                doc.move_param(id, key == UP);
                Ok(())
            });
        }
    }

    /// Formula active, Locked, Important.
    pub(super) fn set_active(&mut self, cx: &mut Cx, key: &str, on: bool) {
        if let (SHOWN, Some(id)) = (key, self.details.user) {
            self.change(cx, |doc| doc.set_param_shown(id, on));
        }
        if let (LOCKED, Some(id)) = (key, self.details.user) {
            let limits = ParamLimits {
                locked: on,
                ..self.details.limits.clone()
            };
            self.change(cx, |doc| doc.set_param_limits(id, limits));
        }
        if let (ACTIVE, Some(target)) = (key, self.selected.clone()) {
            self.change(cx, |doc| doc.set_formula_active(&target, on));
        }
    }
}
