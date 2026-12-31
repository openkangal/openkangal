// SPDX-License-Identifier: AGPL-3.0-or-later
//! Design tables, rules and checks in a document (docs/design/
//! design-table.md): making and changing them, and what drives which
//! parameter. No undo steps of their own: callers work on a copy of the
//! document and keep it when the whole change succeeds.

use super::condition;
use super::expr::{self, FormulaError};
use super::rule::{self, Check, CheckKind, Rule, Stmt};
use super::table::{self, DesignTable, TableLink};
use super::value::{truth_word, Held};
use super::{Evaluated, ParamError, ParamId, ParamKind, ParamRef};
use crate::doc::{Document, Problem};
use serde_json::Map;

/// What sets a parameter's value: the thing's id and name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Driver {
    pub id: ParamId,
    pub name: String,
}

fn gone(id: ParamId) -> ParamError {
    ParamError::Unknown(format!("#{}", id.0))
}

impl Document {
    /// Is anything driving a parameter (a formula, a table, a rule)?
    pub fn has_drivers(&self) -> bool {
        let p = &self.state.parameters;
        !p.relations.is_empty() || !p.tables.is_empty() || !p.rules.is_empty()
    }

    /// The design table, the costing or the rule that sets `target`.
    pub fn table_or_rule_of(&self, target: &ParamRef) -> Option<Driver> {
        let p = &self.state.parameters;
        if let Some(t) = p.tables.iter().find(|t| t.column_of(target).is_some()) {
            return Some(Driver {
                id: t.id,
                name: t.name.clone(),
            });
        }
        if let Some((c, _)) = self.costing_of(target) {
            return Some(Driver {
                id: c.id,
                name: c.name.clone(),
            });
        }
        p.rules
            .iter()
            .filter(|r| !r.deactivated)
            .find(|r| {
                rule::parse(&r.body, &|_| None).is_ok_and(|s| rule::targets(&s).contains(target))
            })
            .map(|r| Driver {
                id: r.id,
                name: r.name.clone(),
            })
    }

    /// What sets `target`: its formula, a design table or a rule.
    pub fn driver_of(&self, target: &ParamRef) -> Option<Driver> {
        match self.state.parameters.relation_of(target) {
            Some(r) => Some(Driver {
                id: r.id,
                name: r.name.clone(),
            }),
            None => self.table_or_rule_of(target),
        }
    }

    pub(crate) fn refuse_table_or_rule(&self, target: &ParamRef) -> Result<(), ParamError> {
        match self.table_or_rule_of(target) {
            Some(d) => Err(ParamError::DrivenBy(self.param_label(target), d.name)),
            None => Ok(()),
        }
    }

    /// A configuration typed into a table's row parameter must be one of
    /// its rows.
    pub(crate) fn check_row_value(&self, target: &ParamRef, value: f64) -> Result<(), ParamError> {
        let ParamRef::User(id) = target else {
            return Ok(());
        };
        match self.state.parameters.tables.iter().find(|t| t.row == *id) {
            Some(t) if !(1.0..=t.rows.len() as f64).contains(&value.round()) => {
                Err(ParamError::Formula(FormulaError::Row {
                    table: t.name.clone(),
                    row: value.round() as i64,
                    rows: t.rows.len(),
                }))
            }
            _ => Ok(()),
        }
    }

    pub fn design_table(&self, id: ParamId) -> Option<&DesignTable> {
        self.state.parameters.tables.iter().find(|t| t.id == id)
    }

    fn design_table_mut(&mut self, id: ParamId) -> Result<&mut DesignTable, ParamError> {
        self.state
            .parameters
            .tables
            .iter_mut()
            .find(|t| t.id == id)
            .ok_or_else(|| gone(id))
    }

    /// The active configuration of table `id`, from 1.
    pub fn table_row(&self, id: ParamId) -> Option<usize> {
        let t = self.design_table(id)?;
        let v = self.state.parameters.user(t.row)?.value.round();
        (v >= 1.0).then_some(v as usize)
    }

    /// Adds a design table with these cells and its configuration
    /// parameter (`DesignTable.1.Row`), on row 1. Nothing is linked yet.
    pub fn add_design_table(
        &mut self,
        columns: Vec<String>,
        rows: Vec<Vec<String>>,
        file: Option<String>,
    ) -> Result<ParamId, ParamError> {
        if columns.is_empty() || rows.is_empty() {
            return Err(ParamError::Refused("err_dt_empty", String::new()));
        }
        let name = self.state.parameters.next_name("DesignTable");
        let row = self.add_user_param(ParamKind::Integer, Some(&format!("{name}.Row")), 1.0)?;
        let table = &mut self.state.parameters;
        let id = table.take_id();
        table.tables.push(DesignTable {
            id,
            name,
            comment: String::new(),
            columns,
            rows,
            links: Vec::new(),
            row,
            row_ids: Vec::new(),
            rows_made: 0,
            file,
            extra: Map::new(),
        });
        Ok(id)
    }

    /// A one-row table of the values `targets` have now (the "with
    /// current parameter values"), linked to them.
    pub fn design_table_of(&mut self, targets: &[ParamRef]) -> Result<ParamId, ParamError> {
        let mut columns = Vec::new();
        let mut row = Vec::new();
        for t in targets {
            let (v, kind) = self
                .param_value(t)
                .ok_or_else(|| ParamError::Unknown(self.param_label(t)))?;
            let (unit, v) = match kind {
                ParamKind::Length => (" (mm)", v),
                ParamKind::Angle => (" (deg)", v.to_degrees()),
                _ => ("", v),
            };
            columns.push(format!("{}{unit}", self.param_label(t)));
            row.push(match self.param_held(t) {
                Some((Held::Truth(yes), _)) => truth_word(yes).to_owned(),
                Some((held, kind)) if kind.is_words() => held.words().to_owned(),
                _ => crate::command::number_text(v, 6),
            });
        }
        let id = self.add_design_table(columns, vec![row], None)?;
        for (column, t) in targets.iter().enumerate() {
            self.link_column(id, column, t)?;
        }
        Ok(id)
    }

    /// Every cell of the linked columns must give its parameter a value.
    fn check_cells(&self, t: &DesignTable, link: &TableLink) -> Result<(), ParamError> {
        let (_, kind) = self
            .param_value(&link.target)
            .ok_or_else(|| ParamError::Unknown(self.param_label(&link.target)))?;
        let never_negative = match &link.target {
            ParamRef::Feature { feature, path } => self
                .feature(*feature)
                .is_some_and(|f| super::fields::non_negative(&f.kind, path)),
            ParamRef::User(_) => false,
        };
        let header = &t.columns[link.column];
        let options = self.choices_of(&link.target);
        for (i, row) in t.rows.iter().enumerate() {
            let held = table::cell_held(header, &row[link.column], kind, options);
            let value = held.and_then(|held| match held {
                Held::Number(v) if never_negative && v < 0.0 => {
                    Err(FormulaError::Negative(v, kind))
                }
                _ => Ok(()),
            });
            if let Err(why) = value {
                let (row, column) = t.cell_name(i, link.column);
                return Err(ParamError::Formula(FormulaError::Cell {
                    row,
                    column,
                    why: Box::new(why),
                }));
            }
        }
        Ok(())
    }

    /// Refuses a table or rule that makes the parameters read each other.
    fn check_no_cycle(&self) -> Result<(), ParamError> {
        match self
            .evaluate_relations(&self.state.parameters.relations)
            .into_iter()
            .find(|e| matches!(e.result, Err(FormulaError::Cycle(_))))
        {
            Some(Evaluated { result: Err(e), .. }) => Err(ParamError::Formula(e)),
            _ => match self.any_circle() {
                Some(e) => Err(ParamError::Formula(e)),
                None => Ok(()),
            },
        }
    }

    /// Links column `column` to `target` (the association), replacing the
    /// link either had. Refused when another formula, table or rule sets
    /// the parameter, or a cell gives it no value.
    pub fn link_column(
        &mut self,
        id: ParamId,
        column: usize,
        target: &ParamRef,
    ) -> Result<(), ParamError> {
        let t = self.design_table(id).ok_or_else(|| gone(id))?.clone();
        if column >= t.columns.len() {
            return Err(ParamError::Refused("err_dt_column", String::new()));
        }
        if self.param_value(target).is_none() {
            return Err(ParamError::Unknown(self.param_label(target)));
        }
        if self.read_only_param(target) {
            return Err(ParamError::ReadOnly(self.param_label(target)));
        }
        if *target == ParamRef::User(t.row) {
            return Err(ParamError::Refused("err_dt_own_row", t.name));
        }
        if let Some(d) = self.driver_of(target).filter(|d| d.id != id) {
            return Err(ParamError::DrivenBy(self.param_label(target), d.name));
        }
        let link = TableLink {
            column,
            target: target.clone(),
        };
        self.check_cells(&t, &link)?;
        let t = self.design_table_mut(id)?;
        t.links
            .retain(|l| l.column != column && l.target != *target);
        t.links.push(link);
        t.links.sort_by_key(|l| l.column);
        self.check_no_cycle()?;
        self.apply_relations();
        Ok(())
    }

    pub fn unlink_column(&mut self, id: ParamId, column: usize) -> Result<(), ParamError> {
        self.design_table_mut(id)?
            .links
            .retain(|l| l.column != column);
        Ok(())
    }

    /// Links every unlinked column to the parameter of its name, where
    /// there is one free to take it. How many were linked; a cell that
    /// gives its parameter no value refuses the whole.
    pub fn associate_by_name(&mut self, id: ParamId) -> Result<usize, ParamError> {
        let t = self.design_table(id).ok_or_else(|| gone(id))?.clone();
        let mut linked = 0;
        for (column, header) in t.columns.iter().enumerate() {
            if t.links.iter().any(|l| l.column == column) {
                continue;
            }
            let Some(target) = self.resolve_param(table::header_name(header)) else {
                continue;
            };
            if self.driver_of(&target).is_some()
                || self.read_only_param(&target)
                || target == ParamRef::User(t.row)
            {
                continue;
            }
            self.link_column(id, column, &target)?;
            linked += 1;
        }
        Ok(linked)
    }

    /// A user parameter for every column of values that has none, named as
    /// the column, and linked ("Create parameters"). How many.
    pub fn create_column_parameters(&mut self, id: ParamId) -> Result<usize, ParamError> {
        let t = self.design_table(id).ok_or_else(|| gone(id))?.clone();
        let row = self.table_row(id).unwrap_or(1).clamp(1, t.rows.len()) - 1;
        let mut made = 0;
        for (column, header) in t.columns.iter().enumerate() {
            let name = table::header_name(header);
            if t.links.iter().any(|l| l.column == column) || self.resolve_param(name).is_some() {
                continue;
            }
            // A column of words (a size's name) stays a column.
            let Some(kind) = t.kind_of_column(column) else {
                continue;
            };
            let value = table::cell_held(header, &t.rows[row][column], kind, &[])?.number();
            let param = self.add_user_param(kind, Some(name), value)?;
            self.link_column(id, column, &ParamRef::User(param))?;
            made += 1;
        }
        Ok(made)
    }

    /// New cells for a table (edited in the dialog, or its file read
    /// again): links follow their column's name, the active configuration
    /// its row; when that row is gone, the one at its place is taken. Refused when a linked cell gives no value.
    pub fn set_table_cells(
        &mut self,
        id: ParamId,
        columns: Vec<String>,
        rows: Vec<Vec<String>>,
    ) -> Result<(), ParamError> {
        if columns.is_empty() || rows.is_empty() {
            return Err(ParamError::Refused("err_dt_empty", String::new()));
        }
        let mut t = self.design_table(id).ok_or_else(|| gone(id))?.clone();
        let names: Vec<String> = t
            .columns
            .iter()
            .map(|c| table::header_name(c).to_owned())
            .collect();
        let active = self.table_row(id).and_then(|r| t.row_id(r - 1));
        t.links = t
            .links
            .iter()
            .filter_map(|l| {
                let name = names.get(l.column)?;
                let column = columns.iter().position(|c| table::header_name(c) == name)?;
                Some(TableLink {
                    column,
                    target: l.target.clone(),
                })
            })
            .collect();
        t.links.sort_by_key(|l| l.column);
        t.take_rows(columns, rows);
        for l in &t.links {
            self.check_cells(&t, l)?;
        }
        let (row, count) = (t.row, t.rows.len());
        // The configuration in use stays the same row, wherever it stands.
        let now = active.and_then(|a| t.row_at(a)).map(|i| i as f64 + 1.0);
        *self.design_table_mut(id)? = t;
        if let Some(p) = self.state.parameters.user.iter_mut().find(|p| p.id == row) {
            p.value = now.unwrap_or(p.value).clamp(1.0, count as f64);
        }
        self.apply_relations();
        Ok(())
    }

    /// The statements of a rule's text, checked: the parameters it sets
    /// are free to take a value and every value can be computed now.
    fn read_rule(&self, text: &str, except: Option<ParamId>) -> Result<Vec<Stmt>, ParamError> {
        let statements = rule::parse(text, &|n| self.resolve_param(n))?;
        for target in rule::targets(&statements) {
            if self.param_value(&target).is_none() {
                return Err(ParamError::Unknown(self.param_label(&target)));
            }
            if self.read_only_param(&target) {
                return Err(ParamError::ReadOnly(self.param_label(&target)));
            }
            if let Some(d) = self.driver_of(&target).filter(|d| Some(d.id) != except) {
                return Err(ParamError::DrivenBy(self.param_label(&target), d.name));
            }
        }
        Ok(statements)
    }

    /// Adds a rule, or gives rule `id` a new text.
    pub fn set_rule(&mut self, id: Option<ParamId>, text: &str) -> Result<ParamId, ParamError> {
        let statements = self.read_rule(text, id)?;
        let body = rule::print(&statements, &expr::stored_ref);
        let id = match id {
            Some(id) => {
                let p = &mut self.state.parameters;
                let r = p
                    .rules
                    .iter_mut()
                    .find(|r| r.id == id)
                    .ok_or_else(|| gone(id))?;
                r.body = body;
                id
            }
            None => {
                let p = &mut self.state.parameters;
                let name = p.next_name("Rule");
                let id = p.take_id();
                p.rules.push(Rule {
                    id,
                    name,
                    body,
                    deactivated: false,
                    extra: Map::new(),
                });
                id
            }
        };
        if let Some(Err(e)) = self
            .evaluate_relations(&self.state.parameters.relations)
            .into_iter()
            .filter(|e| e.id == id)
            .map(|e| e.result)
            .find(Result::is_err)
        {
            return Err(e.into());
        }
        self.check_no_cycle()?;
        self.apply_relations();
        Ok(id)
    }

    /// Adds a check, or changes check `id`. The condition must be readable
    /// and comparable now; whether it holds is the check's business.
    pub fn set_check(
        &mut self,
        id: Option<ParamId>,
        kind: CheckKind,
        text: &str,
        message: &str,
    ) -> Result<ParamId, ParamError> {
        let cond = condition::parse(text, &|n| self.resolve_param(n))?;
        cond.eval_any(&|r| {
            let (held, kind) = self
                .param_held(r)
                .ok_or_else(|| FormulaError::Missing(self.param_label(r)))?;
            Ok(self.val_of(r, held, kind))
        })?;
        let stored = cond.print(&expr::stored_ref);
        let p = &mut self.state.parameters;
        match id {
            Some(id) => {
                let c = p
                    .checks
                    .iter_mut()
                    .find(|c| c.id == id)
                    .ok_or_else(|| gone(id))?;
                c.kind = kind;
                c.condition = stored;
                c.message = message.trim().to_owned();
                Ok(id)
            }
            None => {
                let name = p.next_name("Check");
                let id = p.take_id();
                p.checks.push(Check {
                    id,
                    name,
                    kind,
                    condition: stored,
                    message: message.trim().to_owned(),
                    deactivated: false,
                    extra: Map::new(),
                });
                Ok(id)
            }
        }
    }

    /// A rule's statements or a check's condition as shown, with names.
    pub fn knowledge_text(&self, id: ParamId) -> String {
        let p = &self.state.parameters;
        let name = |r: &ParamRef| self.param_name(r);
        if let Some(r) = p.rules.iter().find(|r| r.id == id) {
            return rule::parse(&r.body, &|_| None)
                .map(|s| rule::print(&s, &name))
                .unwrap_or_else(|_| r.body.clone());
        }
        match p.checks.iter().find(|c| c.id == id) {
            Some(c) => condition::parse(&c.condition, &|_| None)
                .map(|cond| cond.print(&name))
                .unwrap_or_else(|_| c.condition.clone()),
            None => String::new(),
        }
    }

    /// Deletes a design table (with its configuration parameter), a rule or
    /// a check; false when `id` is none of them. Driven parameters keep
    /// their values.
    pub(crate) fn delete_knowledge(&mut self, id: ParamId) -> bool {
        if self.delete_costing(id) {
            return true;
        }
        let p = &mut self.state.parameters;
        if let Some(i) = p.tables.iter().position(|t| t.id == id) {
            let row = p.tables.remove(i).row;
            let _ = self.delete_param(row);
            return true;
        }
        let before = p.rules.len() + p.checks.len();
        p.rules.retain(|r| r.id != id);
        p.checks.retain(|c| c.id != id);
        before != p.rules.len() + p.checks.len()
    }

    /// The design table part of the file check: rows as long as the
    /// header, links inside it, texts readable.
    pub(super) fn check_knowledge(&self) -> Result<(), Problem> {
        let p = &self.state.parameters;
        for t in &p.tables {
            let n = t.columns.len();
            if t.rows.iter().any(|r| r.len() != n)
                || t.links.iter().any(|l| l.column >= n)
                || p.user(t.row).is_none()
                || !t.rows_told_apart()
            {
                return Err(Problem::BadRelation(t.name.clone()));
            }
        }
        for r in &p.rules {
            if rule::parse(&r.body, &|_| None).is_err() {
                return Err(Problem::BadRelation(r.name.clone()));
            }
        }
        for c in &p.checks {
            if condition::parse(&c.condition, &|_| None).is_err() {
                return Err(Problem::BadRelation(c.name.clone()));
            }
        }
        Ok(())
    }
}
