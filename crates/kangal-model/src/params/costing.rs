// SPDX-License-Identifier: AGPL-3.0-or-later
//! The cost of a body as a parameter of its part (docs/design/cost.md, "In
//! the part"). A costing says how the body is made and holds the prices it
//! rests on, so that the part costs the same wherever it is opened. What it
//! comes to is written into user parameters by the crate that works it out
//! (`kangal-cmd-make`, through the registry); formulas, checks and graphs read
//! these like any other, and learn when they are not known.

use super::expr::FormulaError;
use super::{ParamError, ParamId, ParamKind, ParamRef};
use crate::doc::{Document, FeatureId};
use kangal_base::price::Sum;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// The result every costing has: the whole cost of a piece.
pub const TOTAL: &str = "total";

/// The base of the names given to costings.
const BASE: &str = "Costing";

/// How a body is made and what that costs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Costing {
    pub id: ParamId,
    /// `Cost.1`, ...
    pub name: String,
    pub body: FeatureId,
    /// The way of making it, by the key of the crate that judges it.
    pub way: String,
    /// All of its skin gets a coat.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub coated: bool,
    /// Another costing of the same body is the one a part list counts.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub alternative: bool,
    /// The values and prices it rests on, as the file of a shop has them.
    pub shop: Value,
    /// Values of the shop that a parameter of the part gives, by their key.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub links: BTreeMap<String, ParamRef>,
    /// The user parameters its results are written to (`Cost.1`,
    /// `MaterialCost.1`): `total`, and the parts of it that were asked for.
    pub results: BTreeMap<String, ParamId>,
    /// The money of the results; empty: not said.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub currency: String,
    /// The results that are not known: their parameters hold what is known
    /// of them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unknown: Vec<String>,
    /// What is missing for these, as text keys.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub missing: Vec<String>,
    /// What the results were worked out from; empty: not yet.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub stamp: String,
    #[serde(flatten, default, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Value>,
}

impl Costing {
    pub fn new(body: FeatureId, way: &str) -> Costing {
        Costing {
            id: ParamId(0),
            name: String::new(),
            body,
            way: way.to_owned(),
            coated: false,
            alternative: false,
            shop: Value::Null,
            links: BTreeMap::new(),
            results: BTreeMap::new(),
            currency: String::new(),
            unknown: Vec::new(),
            missing: Vec::new(),
            stamp: String::new(),
            extra: Map::new(),
        }
    }

    /// The result kept in parameter `id`.
    fn result(&self, id: ParamId) -> Option<&str> {
        let own = self.results.iter().find(|r| *r.1 == id);
        own.map(|r| r.0.as_str())
    }
}

/// What a costing came to.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outcome {
    /// By result: the money, and whether that is all of it.
    pub results: BTreeMap<String, Sum>,
    pub currency: String,
    pub missing: Vec<String>,
    pub stamp: String,
}

/// The cost of a part, or of all that is in a product.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PartCost {
    pub sum: Sum,
    pub currency: String,
}

impl PartCost {
    /// Nothing is known of it.
    pub fn unknown() -> PartCost {
        let mut out = PartCost::default();
        out.sum.add(None, 1.0);
        out
    }

    /// It is `amount`, in `currency`.
    pub fn known(amount: f64, currency: &str) -> PartCost {
        let mut out = PartCost {
            currency: currency.to_owned(),
            ..PartCost::default()
        };
        out.sum.add(Some(amount), 1.0);
        out
    }

    /// `times` the cost `other` more. One in another money counts as not
    /// known: nothing here says what that is worth.
    pub fn add(&mut self, other: &PartCost, times: f64) {
        if self.currency.is_empty() && self.sum.known == 0.0 {
            self.currency.clone_from(&other.currency);
        }
        if other.sum.known > 0.0 && other.currency != self.currency {
            self.sum.unknown += 1;
            return;
        }
        self.sum.known += other.sum.known * times;
        self.sum.unknown += other.sum.unknown;
    }
}

impl Document {
    pub fn costs(&self) -> &[Costing] {
        &self.state.parameters.costs
    }

    pub fn costing(&self, id: ParamId) -> Option<&Costing> {
        self.costs().iter().find(|c| c.id == id)
    }

    /// The costing whose result `r` is, and which result.
    pub fn costing_of(&self, r: &ParamRef) -> Option<(&Costing, &str)> {
        let ParamRef::User(id) = r else {
            return None;
        };
        self.costs().iter().find_map(|c| Some((c, c.result(*id)?)))
    }

    /// Why the value of `r` is not known; none for all but costs that lack a
    /// price or a part and measures that found nothing.
    pub fn not_known(&self, r: &ParamRef) -> Option<FormulaError> {
        if let Some(why) = r.feature_id().and_then(|f| self.readings.fault(f)) {
            return Some(why.clone());
        }
        let (costing, result) = self.costing_of(r)?;
        let known = !costing.stamp.is_empty() && costing.unknown.iter().all(|u| u != result);
        (!known).then(|| FormulaError::NotKnown {
            name: self.param_label(r),
            missing: costing.missing.clone(),
        })
    }

    /// The value of `r` for whoever goes on with it: a cost that is not known
    /// is refused, never read as a number.
    pub fn known_value(&self, r: &ParamRef) -> Result<(f64, ParamKind), FormulaError> {
        match self.not_known(r) {
            Some(why) => Err(why),
            None => self
                .param_value(r)
                .ok_or_else(|| FormulaError::Missing(self.param_label(r))),
        }
    }

    /// Does the value of `r` follow from a cost, at once or through formulas?
    /// The shape of the part is worked out before its cost, so nothing of the
    /// shape may.
    pub fn follows_cost(&self, r: &ParamRef) -> bool {
        self.leads_to(r, &|r| self.costing_of(r).is_some())
    }

    /// Is `wanted` true of `r` or of anything it is computed from?
    fn leads_to(&self, r: &ParamRef, wanted: &dyn Fn(&ParamRef) -> bool) -> bool {
        if self.costs().is_empty() {
            return false;
        }
        let pairs = self.param_dependences();
        let (mut open, mut seen) = (vec![r.clone()], Vec::new());
        while let Some(r) = open.pop() {
            if wanted(&r) {
                return true;
            }
            if seen.contains(&r) {
                continue;
            }
            let own = pairs.iter().filter(|p| p.0 == r);
            open.extend(own.flat_map(|p| p.1.iter().cloned()));
            seen.push(r);
        }
        false
    }

    /// What has to be worked out before a formula that reads `reads`: a cost
    /// needs the shape of the part, so every driven number of a feature, and
    /// the parameters that give its prices.
    pub(super) fn with_costs(&self, reads: &[ParamRef], shape: &[ParamRef]) -> Vec<ParamRef> {
        let mut out = reads.to_vec();
        let (mut next, mut asked) = (0, Vec::new());
        while let Some(r) = out.get(next).cloned() {
            next += 1;
            let Some((c, _)) = self.costing_of(&r) else {
                continue;
            };
            if asked.contains(&c.id) {
                continue;
            }
            if asked.is_empty() {
                out.extend(shape.iter().cloned());
            }
            asked.push(c.id);
            out.extend(c.links.values().cloned());
        }
        out
    }

    /// Adds `costing`, or changes the one with its id: a parameter for each
    /// of `results`, `total` always among them, is made or let go. What it
    /// comes to is worked out at the next update.
    pub fn set_costing(
        &mut self,
        costing: Costing,
        results: &[&str],
    ) -> Result<ParamId, ParamError> {
        let old = self.costing(costing.id).cloned();
        let mut new = costing;
        new.name = match (new.name.trim(), &old) {
            ("", Some(old)) => old.name.clone(),
            ("", None) => self.state.parameters.next_name(BASE),
            (name, _) => self.check_name(name, old.as_ref().map(|o| o.id))?,
        };
        if old.is_none() {
            new.id = self.state.parameters.take_id();
        }
        new.results = old.map_or_else(BTreeMap::new, |o| o.results);
        for r in new.links.values() {
            let own = |r: &ParamRef| match r {
                ParamRef::User(id) => new.result(*id).is_some(),
                ParamRef::Feature { .. } => false,
            };
            if self.param_value(r).is_none() {
                return Err(ParamError::Unknown(self.param_label(r)));
            }
            if own(r) || self.leads_to(r, &own) {
                let names = vec![new.name.clone(), self.param_label(r)];
                return Err(FormulaError::Cycle(names).into());
            }
        }
        let wanted = |key: &str| key == TOTAL || results.contains(&key);
        let gone: Vec<ParamId> = (new.results.iter())
            .filter(|r| !wanted(r.0))
            .map(|r| *r.1)
            .collect();
        new.results.retain(|key, _| wanted(key));
        for key in std::iter::once(TOTAL).chain(results.iter().copied()) {
            if new.results.contains_key(key) {
                continue;
            }
            let base = match key {
                TOTAL => "Cost".to_owned(),
                key => format!("{}{}Cost", key[..1].to_uppercase(), &key[1..]),
            };
            let name = self.state.parameters.next_name(&base);
            let id = self.add_user_param(ParamKind::Real, Some(&name), 0.0)?;
            new.results.insert(key.to_owned(), id);
            new.stamp.clear();
        }
        let id = new.id;
        if !new.alternative {
            let same = |c: &&mut Costing| c.body == new.body && c.id != id;
            let others = self.state.parameters.costs.iter_mut().filter(same);
            others.for_each(|c| c.alternative = true);
        }
        let costs = &mut self.state.parameters.costs;
        match costs.iter_mut().find(|c| c.id == id) {
            Some(own) => *own = new,
            None => costs.push(new),
        }
        for id in gone {
            self.delete_param(id)?;
        }
        Ok(id)
    }

    /// Lets go of a costing and its parameters, or of the result kept in
    /// parameter `id`; a costing without its total is gone too. False: `id`
    /// is neither.
    pub(super) fn delete_costing(&mut self, id: ParamId) -> bool {
        let is_whole = |c: &Costing| c.id == id || c.result(id) == Some(TOTAL);
        let costs = &mut self.state.parameters.costs;
        if let Some(i) = costs.iter().position(is_whole) {
            let own = costs.remove(i);
            for param in own.results.values() {
                // Read by nothing else that could refuse it.
                let _ = self.delete_param(*param);
            }
            return true;
        }
        for c in costs {
            c.results.retain(|_, own| *own != id);
            // A price it gave stays as it was.
            c.links.retain(|_, r| *r != ParamRef::User(id));
        }
        false
    }

    /// Keeps what costing `id` came to. True when a value changed.
    pub fn keep_cost(&mut self, id: ParamId, outcome: Outcome) -> bool {
        let table = &mut self.state.parameters;
        let Some(c) = table.costs.iter_mut().find(|c| c.id == id) else {
            return false;
        };
        let sum = |key: &String| outcome.results.get(key).cloned();
        let unknown: Vec<String> = (c.results.keys())
            .filter(|key| sum(key).is_none_or(|s| s.whole().is_none()))
            .cloned()
            .collect();
        let mut changed = c.unknown != unknown || c.stamp.is_empty();
        for (key, param) in &c.results {
            let value = sum(key).map_or(0.0, |s| s.known);
            if let Some(p) = table.user.iter_mut().find(|p| p.id == *param) {
                changed |= p.value != value;
                p.value = value;
            }
        }
        c.unknown = unknown;
        c.currency = outcome.currency;
        c.missing = outcome.missing;
        c.stamp = outcome.stamp;
        changed
    }

    /// What this part costs: its costings that a part list counts; none when
    /// it has none.
    pub fn part_cost(&self) -> Option<PartCost> {
        let mut out: Option<PartCost> = None;
        for c in self.costs().iter().filter(|c| !c.alternative) {
            let total = c.results.get(TOTAL).map(|id| ParamRef::User(*id));
            let Some(total) = total else { continue };
            let mut own = PartCost {
                currency: c.currency.clone(),
                ..PartCost::default()
            };
            let known = self.param_value(&total).map_or(0.0, |v| v.0);
            own.sum.known = known;
            own.sum.unknown = usize::from(self.not_known(&total).is_some());
            out.get_or_insert_with(PartCost::default).add(&own, 1.0);
        }
        out
    }

    /// The costings of a file: their parameters are there, once each.
    pub(super) fn check_costs(&self) -> Result<(), crate::doc::Problem> {
        let table = &self.state.parameters;
        let mut seen: Vec<ParamId> = Vec::new();
        for c in &table.costs {
            let mut own = c.results.values();
            let sound = own.all(|id| {
                let is_new = !seen.contains(id);
                seen.push(*id);
                is_new && table.user(*id).is_some()
            });
            if !sound || !c.results.contains_key(TOTAL) {
                return Err(crate::doc::Problem::BadRelation(c.name.clone()));
            }
        }
        Ok(())
    }
}
