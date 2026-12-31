// SPDX-License-Identifier: AGPL-3.0-or-later
//! Versions (`asm_versions`) and Size of a Component (`asm_component_size`),
//! docs/design/product-versions.md: the table of the versions of a product,
//! and which row of its table a part shows.
//!
//! As in Design Table every change is made at once, as one undo step.

mod grid;
mod size;

pub use size::ComponentSize;

use crate::command::{
    Command, Cx, Field, FieldValue, Flow, ListRow, Pick, Request, SelFilter, SelItem, Sheet,
};
use crate::doc::Document;
use crate::i18n::{tr, Lang};
use crate::params::ParamRef;
use crate::product::{component_of, is_root_item, view_id, ComponentId, ConstraintId};
use crate::product_versions::{Column, Refusal, VersionId, Versions, FIRST};

const TABLE: &str = "f_ver_table";
const USE: &str = "f_ver_use";
const NEW: &str = "f_ver_new";
const DELETE: &str = "f_ver_delete";
const ALONE: &str = "f_ver_alone";
const COMPONENT: &str = "f_ver_component";
const ADD_ON: &str = "f_ver_add_on";
const ADD_SIZE: &str = "f_ver_add_size";
const VALUES: &str = "f_ver_values";
const ADD_VALUE: &str = "f_ver_add_value";
const HOLDS: &str = "f_ver_constraints";
const ADD_HOLDS: &str = "f_ver_add_holds";
const COLUMNS: &str = "f_ver_columns";
const DROP: &str = "f_ver_drop";

/// The component of the product at the top a pick stands for.
fn picked(cx: &Cx, item: &SelItem) -> Option<ComponentId> {
    let (SelItem::Feature(f) | SelItem::Sub { feature: f, .. }) = item else {
        return None;
    };
    if is_root_item(*f) {
        return None;
    }
    Some(cx.doc.product()?.component(component_of(*f))?.id)
}

/// Gives a product without versions its first one, the product as it stands.
pub(super) fn begin(doc: &mut Document) -> Result<(), &'static str> {
    let made = doc.add_version("+").map_err(Refusal::key)?;
    doc.delete_version(made).map_err(Refusal::key)
}

/// `column` becomes one of the table, if it is none.
pub(super) fn add_column(doc: &mut Document, column: &Column) -> Result<(), &'static str> {
    let versions = doc.versions().ok_or("err_version_gone")?;
    if versions.columns().contains(column) {
        return Ok(());
    }
    let first = versions.list.first().ok_or("err_version_gone")?.id;
    let now = doc.version_cell(column).ok_or("err_version_cell")?;
    doc.set_version_cell(first, now).map_err(Refusal::key)
}

#[derive(Default)]
pub struct VersionsCommand {
    lang: Lang,
    /// The version whose line is chosen.
    chosen: Option<VersionId>,
    component: Option<ComponentId>,
    value: Option<ParamRef>,
    constraint: Option<ConstraintId>,
    column: Option<usize>,
    // As of the last sync.
    versions: Option<Versions>,
    sheet: Sheet,
    has_sizes: bool,
    values: Vec<(ParamRef, String)>,
    constraints: Vec<(ConstraintId, String)>,
    columns: Vec<(Column, String)>,
}

impl VersionsCommand {
    pub fn new(lang: Lang) -> Self {
        VersionsCommand {
            lang,
            ..Self::default()
        }
    }

    /// Runs a change of the product as one undo step; a refusal leaves it as
    /// it was.
    fn change(
        &mut self,
        cx: &mut Cx,
        f: impl FnOnce(&Cx, &mut Document) -> Result<(), &'static str>,
    ) -> Result<(), &'static str> {
        let mut trial = cx.doc.without_history();
        f(cx, &mut trial)?;
        if trial.state != cx.doc.state {
            cx.doc.checkpoint();
            cx.doc.state = trial.state;
            // The constraints move what a changed value or size moves, once
            // the view has the new shapes.
            cx.constraints.settle = true;
        }
        self.sync(cx);
        Ok(())
    }

    fn at(&self) -> Option<usize> {
        let versions = self.versions.as_ref()?;
        versions.list.iter().position(|v| Some(v.id) == self.chosen)
    }

    fn add(&mut self, cx: &mut Cx, column: Column) -> Result<Flow, &'static str> {
        self.change(cx, |_, doc| {
            if doc.versions().is_none() {
                begin(doc)?;
            }
            add_column(doc, &column)
        })?;
        Ok(Flow::Continue)
    }
}

/// `Version 2`, the first number that is free.
fn free_name(versions: Option<&Versions>, lang: Lang) -> String {
    let taken = |name: &str| versions.is_some_and(|v| v.list.iter().any(|v| v.name == name));
    (2..)
        .map(|n| tr(lang, "ver_new_name").replacen("{}", &n.to_string(), 1))
        .find(|n| !taken(n))
        .unwrap_or_else(|| FIRST.to_owned())
}

impl Command for VersionsCommand {
    fn id(&self) -> &'static str {
        "asm_versions"
    }

    fn prompt(&self) -> &'static str {
        "prompt_asm_versions"
    }

    fn enter_closes(&self) -> bool {
        false
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::Component),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        cx.doc.product().ok_or("err_asm_not_product")?;
        self.component = cx.selection.iter().find_map(|item| picked(cx, item));
        self.chosen = cx.doc.versions().map(|v| v.active);
        self.sync(cx);
        Ok(Flow::Continue)
    }

    fn held(&self) -> Vec<SelItem> {
        let item = |c: &ComponentId| SelItem::Feature(view_id(*c, 0));
        self.component.iter().map(item).collect()
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let button = |key, enabled| row(key, FieldValue::Button { enabled });
        let list = |key, rows, selected| row(key, FieldValue::List { rows, selected });
        let chosen = self.at();
        let active = self.versions.as_ref().map(|v| v.active);
        let mut out = Vec::new();
        if self.versions.is_some() {
            out.push(row(
                TABLE,
                FieldValue::Table {
                    rows: self.sheet.rows.len(),
                    selected: chosen,
                },
            ));
            out.push(button(USE, chosen.is_some() && self.chosen != active));
        }
        out.push(button(NEW, true));
        if let Some(v) = &self.versions {
            let can_go = chosen.is_some_and(|i| i > 0) && self.chosen != active;
            out.push(button(DELETE, can_go));
            out.push(row(ALONE, FieldValue::Bool(v.alone)));
        }
        out.push(row("f_ver_sets", FieldValue::Heading));
        out.push(row(
            COMPONENT,
            FieldValue::Slot {
                filled: self.component.map(|c| Pick::Feature(view_id(c, 0))),
                active: true,
            },
        ));
        out.push(button(ADD_ON, self.component.is_some()));
        out.push(button(ADD_SIZE, self.component.is_some() && self.has_sizes));
        if !self.values.is_empty() {
            let at = |r: &ParamRef| self.values.iter().position(|v| v.0 == *r);
            let at = self.value.as_ref().and_then(at);
            out.push(list(VALUES, self.values.len(), at));
            out.push(button(ADD_VALUE, at.is_some()));
        }
        if !self.constraints.is_empty() {
            let at = |k: ConstraintId| self.constraints.iter().position(|c| c.0 == k);
            let at = self.constraint.and_then(at);
            out.push(list(HOLDS, self.constraints.len(), at));
            out.push(button(ADD_HOLDS, at.is_some()));
        }
        if !self.columns.is_empty() {
            out.push(list(COLUMNS, self.columns.len(), self.column));
            out.push(button(DROP, self.column.is_some()));
        }
        out
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        let plain = |t: &String| ListRow::plain(t.clone());
        match key {
            VALUES => self.values.iter().map(|v| plain(&v.1)).collect(),
            HOLDS => self.constraints.iter().map(|v| plain(&v.1)).collect(),
            COLUMNS => self.columns.iter().map(|v| plain(&v.1)).collect(),
            _ => Vec::new(),
        }
    }

    fn sheet(&self, _key: &str) -> Sheet {
        self.sheet.clone()
    }

    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        match key {
            TABLE => {
                let all = self.versions.as_ref().map(|v| v.list.as_slice());
                let v = row.and_then(|i| all.unwrap_or_default().get(i));
                self.chosen = v.map(|v| v.id);
            }
            VALUES => self.value = row.and_then(|i| self.values.get(i)).map(|v| v.0.clone()),
            HOLDS => self.constraint = row.and_then(|i| self.constraints.get(i)).map(|v| v.0),
            COLUMNS => self.column = row.filter(|i| *i < self.columns.len()),
            _ => {}
        }
    }

    fn set_cell(
        &mut self,
        cx: &mut Cx,
        _key: &str,
        cell: (usize, usize),
        text: &str,
    ) -> Result<(), &'static str> {
        let shown = self
            .sheet
            .rows
            .get(cell.0)
            .and_then(|r| r.cells.get(cell.1));
        // A number left as it is shown keeps the decimals it has.
        if shown.is_some_and(|c| c.text == text.trim()) {
            return Ok(());
        }
        let lang = self.lang;
        self.change(cx, |cx, doc| grid::write(cx, doc, cell, text, lang))
    }

    fn set_text(&mut self, cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        match key {
            TABLE => {
                let lang = self.lang;
                self.change(cx, |cx, doc| grid::paste(cx, doc, text, lang))
            }
            _ => Ok(()),
        }
    }

    fn set_field_in(&mut self, cx: &mut Cx, key: &str, value: FieldValue) {
        match (key, value) {
            (COMPONENT, FieldValue::Slot { filled: None, .. }) => {
                self.component = None;
                self.sync(cx);
            }
            (ALONE, FieldValue::Bool(on)) => {
                // Nothing here refuses.
                let _ = self.change(cx, |_, doc| {
                    // What was changed so far goes where it went so far.
                    doc.take_version_edits();
                    let versions = doc.product_mut().and_then(|p| p.versions.as_mut());
                    if let Some(v) = versions {
                        v.alone = on;
                    }
                    Ok(())
                });
            }
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if let Some(c) = picked(cx, item) {
            self.component = Some(c);
            self.sync(cx);
        }
        Flow::Continue
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        match key {
            USE => {
                let id = self.chosen.ok_or("err_version_gone")?;
                let mut skipped = 0;
                self.change(cx, |_, doc| {
                    skipped = doc.choose_version(id).skipped;
                    Ok(())
                })?;
                if skipped > 0 {
                    cx.note = Some(("note_version_skipped", skipped.to_string()));
                }
            }
            NEW => {
                let name = free_name(self.versions.as_ref(), self.lang);
                let mut made = None;
                self.change(cx, |_, doc| {
                    made = Some(doc.add_version(&name).map_err(Refusal::key)?);
                    Ok(())
                })?;
                self.chosen = made;
            }
            DELETE => {
                let id = self.chosen.ok_or("err_version_gone")?;
                self.change(cx, |_, doc| doc.delete_version(id).map_err(Refusal::key))?;
            }
            ADD_ON | ADD_SIZE => {
                let c = self.component.ok_or("err_asm_state_none")?;
                let column = match key {
                    ADD_ON => Column::On(c),
                    _ => Column::Shows(c),
                };
                return self.add(cx, column);
            }
            ADD_VALUE => {
                let r = self.value.clone().ok_or("err_version_cell")?;
                return self.add(cx, Column::Value(r));
            }
            ADD_HOLDS => {
                let k = self.constraint.ok_or("err_version_cell")?;
                return self.add(cx, Column::Holds(k));
            }
            DROP => {
                let column = self.column.and_then(|i| self.columns.get(i));
                let column = column.ok_or("err_version_cell")?.0.clone();
                self.change(cx, |_, doc| {
                    let first = doc.versions().and_then(|v| v.list.first()).map(|v| v.id);
                    let first = first.ok_or("err_version_gone")?;
                    doc.clear_version_cell(first, &column).map_err(Refusal::key)
                })?;
                self.column = None;
            }
            _ => {}
        }
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        // What was changed outside the dialog is shown where it goes.
        let mut now = cx.doc.without_history();
        now.take_version_edits();
        self.versions = now.versions().cloned();
        let lang = self.lang;
        self.sheet = match &self.versions {
            Some(v) => grid::sheet(cx, v, lang),
            None => Sheet::default(),
        };
        let columns = self.versions.as_ref().map(Versions::columns);
        let columns = columns.unwrap_or_default();
        if self.at().is_none() {
            self.chosen = self.versions.as_ref().map(|v| v.active);
        }
        let Some(p) = cx.doc.product() else {
            return;
        };
        self.component = self.component.filter(|c| p.component(*c).is_some());
        self.has_sizes = self
            .component
            .is_some_and(|c| !grid::offered(cx, c).is_empty());
        self.constraints = (p.constraints.iter())
            .filter(|k| !columns.contains(&Column::Holds(k.id)))
            .map(|k| (k.id, k.name.clone()))
            .collect();
        let free = |r: &ParamRef| cx.doc.driver_of(r).is_none() && !cx.doc.read_only_param(r);
        self.values = (cx.doc.param_rows().into_iter())
            .filter(|r| free(&r.target) && !columns.contains(&Column::Value(r.target.clone())))
            .map(|r| (r.target, r.name))
            .collect();
        self.columns = columns
            .into_iter()
            .map(|c| {
                let text = grid::label(&cx.doc, &c, lang);
                (c, text)
            })
            .collect();
        self.column = self.column.filter(|i| *i < self.columns.len());
    }

    fn ok(&mut self, _cx: &mut Cx) -> Result<Flow, &'static str> {
        Ok(Flow::Finish)
    }
}
