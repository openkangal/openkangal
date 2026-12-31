// SPDX-License-Identifier: AGPL-3.0-or-later
//! Who reads a value, and what becomes of them when it goes (docs/design/
//! values.md): the value it has now is written in its place, or their
//! formulas go with it. Never without being told.

use super::expr::{self, Expr, UnitLit};
use super::rule;
use super::value::Held;
use super::{condition, ParamError, ParamId, ParamKind, ParamRef};
use crate::doc::{Document, FeatureId};
use serde::{Deserialize, Serialize};

/// What becomes of the formulas, rules and checks that read a value that is
/// deleted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Readers {
    /// The value it has now stands in its place.
    #[default]
    KeepValue,
    /// They are deleted too; what they set keeps its value.
    Delete,
}

/// A formula, rule, check or costing that reads a value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reader {
    pub id: ParamId,
    /// `Width = Length.1 * 2`, `Rule.1`, `Check.1: H > 5mm`.
    pub text: String,
}

/// `held` as it is written in a formula.
pub fn literal(held: &Held, kind: ParamKind) -> Expr {
    let with = |v: f64, unit: &str| Expr::Num(v, UnitLit::from_name(unit));
    match (held, kind) {
        (Held::Truth(yes), _) => Expr::Truth(*yes),
        (Held::Text(t) | Held::Choice(t), _) => Expr::Text(t.clone()),
        (Held::Number(v), ParamKind::Length) => with(*v, "mm"),
        (Held::Number(v), ParamKind::Angle) => {
            // Whole degrees as people write them, where that is the value.
            let deg = (v.to_degrees() * 1e9).round() / 1e9;
            match (deg.to_radians() - v).abs() <= 1e-15 * v.abs().max(1.0) {
                true => with(deg, "deg"),
                false => with(*v, "rad"),
            }
        }
        (Held::Number(v), ParamKind::Area) => with(*v, "mm2"),
        (Held::Number(v), ParamKind::Volume) => with(*v, "mm3"),
        (Held::Number(v), ParamKind::Mass) => with(*v, "kg"),
        (Held::Number(v), ParamKind::Force) => with(*v, "N"),
        (Held::Number(v), _) => Expr::Num(*v, None),
    }
}

impl Document {
    /// What reads `r` directly, by name, in the order of the tree.
    pub fn readers_shown(&self, r: &ParamRef) -> Vec<Reader> {
        let p = &self.state.parameters;
        let reads = |refs: Vec<ParamRef>| refs.contains(r);
        let mut out: Vec<Reader> = Vec::new();
        for f in p.relations.iter().filter(|f| reads(f.reads())) {
            out.push(Reader {
                id: f.id,
                text: format!(
                    "{} = {}",
                    self.param_label(&f.target),
                    self.formula_text(&f.formula)
                ),
            });
        }
        for own in &p.rules {
            let body = rule::parse(&own.body, &|_| None).unwrap_or_default();
            if reads(rule::all_refs(&body)) {
                out.push(Reader {
                    id: own.id,
                    text: own.name.clone(),
                });
            }
        }
        for c in &p.checks {
            let refs = condition::parse(&c.condition, &|_| None).map(|c| c.refs());
            if reads(refs.unwrap_or_default()) {
                out.push(Reader {
                    id: c.id,
                    text: format!("{}: {}", c.name, self.knowledge_text(c.id)),
                });
            }
        }
        for c in self.costs() {
            if c.links.values().any(|l| l == r) {
                out.push(Reader {
                    id: c.id,
                    text: c.name.clone(),
                });
            }
        }
        out
    }

    /// How many more parameters follow `r` through those that read it.
    pub fn behind_readers(&self, r: &ParamRef) -> usize {
        let all = self.dependent_params(r, true);
        all.iter().filter(|d| d.1 > 1).count()
    }

    /// Writes the value they have now in the place of the parameters `gone`
    /// tells, wherever one is read.
    pub(crate) fn put_values(&mut self, gone: &dyn Fn(&ParamRef) -> bool) {
        let put = |r: &ParamRef| match self.param_held(r).filter(|_| gone(r)) {
            Some((held, kind)) => literal(&held, kind),
            None => Expr::Ref(r.clone()),
        };
        let any = |refs: Vec<ParamRef>| refs.iter().any(gone);
        let p = &self.state.parameters;
        let mut relations = p.relations.clone();
        for f in relations.iter_mut().filter(|f| any(f.reads())) {
            if let Ok(e) = expr::parse(&f.formula, &|_| None) {
                f.formula = e.with_refs(&put).print(&expr::stored_ref);
            }
        }
        let mut rules = p.rules.clone();
        for own in &mut rules {
            let Ok(body) = rule::parse(&own.body, &|_| None) else {
                continue;
            };
            if any(rule::all_refs(&body)) {
                own.body = rule::print(&rule::with_refs(&body, &put), &expr::stored_ref);
            }
        }
        let mut checks = p.checks.clone();
        for c in &mut checks {
            let Ok(cond) = condition::parse(&c.condition, &|_| None) else {
                continue;
            };
            if any(cond.refs()) {
                c.condition = cond.with_refs(&put).print(&expr::stored_ref);
            }
        }
        let p = &mut self.state.parameters;
        (p.relations, p.rules, p.checks) = (relations, rules, checks);
    }

    /// The same for all values of a feature that is deleted.
    pub(crate) fn put_feature_values(&mut self, feature: FeatureId) {
        self.put_values(&|r| r.feature_id() == Some(feature));
    }

    /// Deletes a user parameter, what reads it treated as `readers` says; a
    /// formula, table, rule or check by its id is deleted as
    /// [`Document::delete_param`] does. A parameter a rule sets is refused.
    pub fn delete_param_as(&mut self, id: ParamId, readers: Readers) -> Result<(), ParamError> {
        let r = ParamRef::User(id);
        let p = &self.state.parameters;
        let is_free = p.user(id).is_some()
            && p.tables.iter().all(|t| t.row != id)
            && self.costing_of(&r).is_none();
        if !is_free {
            return self.delete_param(id);
        }
        let sets = |own: &&rule::Rule| {
            rule::parse(&own.body, &|_| None).is_ok_and(|b| rule::targets(&b).contains(&r))
        };
        if let Some(own) = p.rules.iter().find(sets) {
            let by = own.name.clone();
            return Err(ParamError::DrivenBy(self.param_label(&r), by));
        }
        match readers {
            Readers::KeepValue => self.put_values(&|own| *own == r),
            Readers::Delete => {
                let gone: Vec<ParamId> = self.readers_shown(&r).iter().map(|x| x.id).collect();
                let p = &mut self.state.parameters;
                p.rules.retain(|x| !gone.contains(&x.id));
                p.checks.retain(|x| !gone.contains(&x.id));
            }
        }
        self.delete_param(id)?;
        self.apply_relations();
        Ok(())
    }
}
