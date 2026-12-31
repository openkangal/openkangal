// SPDX-License-Identifier: AGPL-3.0-or-later
//! What drives the parameters and in which order (docs/design/parameters.md
//! §5, design-table.md §5): formulas, design table cells and rule
//! assignments are all *drivers* of one parameter each, evaluated after
//! what they read; checks are evaluated on the result.

use super::condition;
use super::expr::{self, BareUnits, Expr, FormulaError};
use super::order;
use super::rule::{self, Stmt};
use super::table::{self, DesignTable};
use super::value::{assign_val, Held, Val};
use super::{fields, ParamId, ParamRef, Relation};
use crate::doc::Document;
use std::collections::BTreeMap;

/// One relation's, table cell's or rule assignment's result in an update.
#[derive(Clone, Debug, PartialEq)]
pub struct Evaluated {
    /// The relation, table or rule.
    pub id: ParamId,
    pub target: ParamRef,
    pub result: Result<Held, FormulaError>,
}

enum Source<'a> {
    Formula(Result<Expr, FormulaError>),
    Cell(&'a DesignTable, usize),
    Rule(std::rc::Rc<Result<Vec<Stmt>, FormulaError>>),
}

struct Driver<'a> {
    id: ParamId,
    target: ParamRef,
    reads: Vec<ParamRef>,
    source: Source<'a>,
}

impl Document {
    fn drivers<'a>(&'a self, relations: &[Relation]) -> Vec<Driver<'a>> {
        let mut out: Vec<Driver> = relations
            .iter()
            .filter(|r| !r.deactivated)
            .map(|r| {
                let parsed = expr::parse(&r.formula, &|_| None);
                Driver {
                    id: r.id,
                    target: r.target.clone(),
                    reads: parsed.as_ref().map(|e| e.refs()).unwrap_or_default(),
                    source: Source::Formula(parsed),
                }
            })
            .collect();
        let table = &self.state.parameters;
        for t in &table.tables {
            out.extend(t.links.iter().map(|l| Driver {
                id: t.id,
                target: l.target.clone(),
                reads: vec![ParamRef::User(t.row)],
                source: Source::Cell(t, l.column),
            }));
        }
        for r in table.rules.iter().filter(|r| !r.deactivated) {
            let parsed = std::rc::Rc::new(rule::parse(&r.body, &|_| None));
            let Ok(statements) = parsed.as_ref() else {
                continue;
            };
            out.extend(rule::targets(statements).into_iter().map(|target| Driver {
                id: r.id,
                reads: rule::reads(statements, &target),
                target,
                source: Source::Rule(parsed.clone()),
            }));
        }
        out
    }

    /// Every driven parameter with the ones it is computed from.
    pub(super) fn param_dependences(&self) -> Vec<(ParamRef, Vec<ParamRef>)> {
        self.dependences_with(&self.state.parameters.relations)
    }

    /// All that the drivers read, with these formulas.
    pub(super) fn reads_of_drivers(&self, relations: &[Relation]) -> Vec<ParamRef> {
        let drivers = self.drivers(relations);
        drivers.into_iter().flat_map(|d| d.reads).collect()
    }

    /// [`Self::param_dependences`] with these formulas.
    pub(super) fn dependences_with(
        &self,
        relations: &[Relation],
    ) -> Vec<(ParamRef, Vec<ParamRef>)> {
        let drivers = self.drivers(relations);
        let mut out: Vec<_> = drivers.into_iter().map(|d| (d.target, d.reads)).collect();
        for c in self.costs() {
            let reads: Vec<ParamRef> = c.links.values().cloned().collect();
            let results = c.results.values().map(|id| ParamRef::User(*id));
            out.extend(results.map(|r| (r, reads.clone())));
        }
        out
    }

    /// The value one driver gives, `values` holding what earlier drivers
    /// gave.
    fn drive(&self, d: &Driver, values: &BTreeMap<ParamRef, Held>) -> Result<Held, FormulaError> {
        let (current, kind) = self
            .param_held(&d.target)
            .ok_or_else(|| FormulaError::Missing(self.param_label(&d.target)))?;
        let options = self.choices_of(&d.target);
        let value = |r: &ParamRef| -> Result<Val, FormulaError> {
            let known = self.known_val(r)?;
            Ok(match (values.get(r), self.param_value(r)) {
                (Some(v), Some((_, k))) => self.val_of(r, v.clone(), k),
                _ => known,
            })
        };
        let formula = |e: &Expr| {
            let v = expr::eval_any(e, &value, BareUnits::FORMULA)?;
            assign_val(v, kind, options, BareUnits::FORMULA)
        };
        let v = match &d.source {
            Source::Formula(e) => formula(&e.clone()?)?,
            Source::Rule(statements) => {
                let statements = statements.as_ref().as_ref().map_err(Clone::clone)?;
                match rule::assignment(statements, &d.target, &value)? {
                    Some(e) => formula(e)?,
                    // This path of the rule leaves it as it is.
                    None => current,
                }
            }
            Source::Cell(t, column) => {
                let chosen = value(&ParamRef::User(t.row))?.number_for("row")?.v.round();
                let row = (chosen >= 1.0)
                    .then(|| t.rows.get(chosen as usize - 1))
                    .flatten()
                    .ok_or_else(|| FormulaError::Row {
                        table: t.name.clone(),
                        row: chosen as i64,
                        rows: t.rows.len(),
                    })?;
                let header = t.columns.get(*column).map_or("", String::as_str);
                let cell = row.get(*column).map_or("", String::as_str);
                table::cell_held(header, cell, kind, options).map_err(|why| {
                    let (row, column) = t.cell_name(chosen as usize - 1, *column);
                    FormulaError::Cell {
                        row,
                        column,
                        why: Box::new(why),
                    }
                })?
            }
        };
        // A count or a dimension of a feature cannot be negative.
        if let (ParamRef::Feature { feature, path }, &Held::Number(v)) = (&d.target, &v) {
            let f = self.feature(*feature);
            if v < 0.0 && f.is_some_and(|f| fields::non_negative(&f.kind, path)) {
                return Err(FormulaError::Negative(v, kind));
            }
        }
        self.check_held(&d.target, &v)?;
        Ok(v)
    }

    /// Evaluates `relations` (with the document's tables and rules) in
    /// dependency order: each driver's value or why it has none. Pure:
    /// nothing is written.
    pub fn evaluate_relations(&self, relations: &[Relation]) -> Vec<Evaluated> {
        let mut drivers = self.drivers(relations);
        if !self.costs().is_empty() {
            let targets = drivers.iter().map(|d| &d.target);
            let shape = targets.filter(|t| t.feature_id().is_some());
            let shape: Vec<ParamRef> = shape.cloned().collect();
            for d in &mut drivers {
                d.reads = self.with_costs(&d.reads, &shape);
            }
        }
        let mut targets: BTreeMap<&ParamRef, Vec<usize>> = BTreeMap::new();
        for (i, d) in drivers.iter().enumerate() {
            targets.entry(&d.target).or_default().push(i);
        }
        // reads[i]: the drivers whose targets driver i reads.
        let reads: Vec<Vec<usize>> = drivers
            .iter()
            .map(|d| {
                let mut own: Vec<usize> = Vec::new();
                for &j in d.reads.iter().filter_map(|r| targets.get(r)).flatten() {
                    if !own.contains(&j) {
                        own.push(j);
                    }
                }
                own
            })
            .collect();
        let (order, left) = order::work_order(&reads);
        let mut out: Vec<Evaluated> = Vec::with_capacity(drivers.len());
        let mut values: BTreeMap<ParamRef, Held> = BTreeMap::new();
        // What has no value, and the first thing that failed on the way.
        let mut failed: BTreeMap<ParamRef, String> = BTreeMap::new();
        for &i in &order {
            let d = &drivers[i];
            let result = match d.reads.iter().find_map(|r| failed.get(r)) {
                Some(first) => Err(FormulaError::Upstream(first.clone())),
                None => self.drive(d, &values),
            };
            match &result {
                Ok(v) => {
                    values.insert(d.target.clone(), v.clone());
                }
                Err(why) => {
                    let first = match why {
                        FormulaError::Upstream(first) => first.clone(),
                        _ => self.param_label(&d.target),
                    };
                    failed.insert(d.target.clone(), first);
                }
            }
            out.push(Evaluated {
                id: d.id,
                target: d.target.clone(),
                result,
            });
        }
        if left.is_empty() {
            return out;
        }
        let name = |i: usize| self.param_label(&drivers[i].target);
        let round: Vec<usize> = order::knots(&reads, &left).concat();
        out.extend(left.iter().map(|&i| {
            // In the circle: the shortest way round from here. Only behind
            // it: what it waits for.
            let why = match round.contains(&i) {
                true => order::way_round(&reads, i)
                    .map(|way| FormulaError::Cycle(way.into_iter().map(name).collect())),
                false => order::way(&reads, i, &round)
                    .and_then(|way| way.last().map(|&j| FormulaError::Upstream(name(j)))),
            };
            Evaluated {
                id: drivers[i].id,
                target: drivers[i].target.clone(),
                result: Err(why.unwrap_or_else(|| FormulaError::Cycle(vec![name(i)]))),
            }
        }));
        out
    }

    /// The relations, tables and rules that fail now, with why (one entry
    /// each, the first failure).
    pub fn relation_errors(&self) -> Vec<(ParamId, FormulaError)> {
        let mut out: Vec<(ParamId, FormulaError)> = Vec::new();
        for e in self.evaluate_relations(&self.state.parameters.relations) {
            if let Err(err) = e.result {
                if !out.iter().any(|o| o.0 == e.id) {
                    out.push((e.id, err));
                }
            }
        }
        // A rule that cannot be read drives nothing: it says so here.
        for r in &self.state.parameters.rules {
            if let Err(err) = rule::parse(&r.body, &|_| None) {
                out.push((r.id, err));
            }
        }
        out
    }

    /// Every active check: whether it holds, or why it cannot tell.
    pub fn check_results(&self) -> Vec<(ParamId, Result<bool, FormulaError>)> {
        let value = |r: &ParamRef| self.known_val(r);
        self.state
            .parameters
            .checks
            .iter()
            .filter(|c| !c.deactivated)
            .map(|c| {
                let result = condition::parse(&c.condition, &|_| None)
                    .and_then(|cond| cond.eval_any(&value));
                (c.id, result)
            })
            .collect()
    }

    /// Whether check `id` is violated (false when it holds, is inactive or
    /// cannot be evaluated).
    pub fn check_violated(&self, id: ParamId) -> bool {
        self.check_results()
            .iter()
            .any(|r| r.0 == id && r.1 == Ok(false))
    }
}
