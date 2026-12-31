// SPDX-License-Identifier: AGPL-3.0-or-later
//! A plugin's result made again with other values takes the place of the
//! old one (docs/design/plugin-results.md, "In place"). The features that
//! came again keep their ids, so whatever is built on them, picked on their
//! faces or driven by a formula stays with them.
//!
//! [`Document::result_change`] works the change out, [`Document::apply_change`]
//! carries it out; the first needs what the script made, the second only the
//! change itself, so a journal does the same without the plugin.

use super::{MadeFeature, MadeParameter, PluginResult};
use crate::doc::{Document, Feature, FeatureId, FeatureKind};
use crate::graphics::Graphics;
use crate::params::{expr, ParamId, ParamRef, Relation, UserParam};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// What becomes of a result.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ResultChange {
    /// A feature of the result as it is now.
    pub at: FeatureId,
    /// The result as it is remembered from now on.
    pub result: PluginResult,
    /// Features that are new or other than before, in the order they are
    /// put in.
    pub features: Vec<Placed>,
    /// Features the plugin no longer makes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gone: Vec<FeatureId>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub graphics: Vec<(FeatureId, Graphics)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub user: Vec<UserParam>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub relations: Vec<Relation>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gone_parameters: Vec<ParamId>,
    /// The first ids nothing has.
    pub next_id: u64,
    pub next_parameter: u64,
}

/// A feature and where it goes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Placed {
    pub feature: Feature,
    pub at: Place,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Place {
    /// Where the feature with its id is.
    Same,
    After(FeatureId),
    /// Behind everything: a new body or set.
    End,
}

/// The new features by the old ones they stand for: the first pad of a run
/// is the first pad of the other.
fn partners(old: &[MadeFeature], new: &[MadeFeature]) -> BTreeMap<FeatureId, FeatureId> {
    let mut taken: Vec<FeatureId> = Vec::new();
    let mut out = BTreeMap::new();
    for n in new {
        let free = |o: &&MadeFeature| o.kind == n.kind && !taken.contains(&o.feature);
        if let Some(o) = old.iter().find(free) {
            taken.push(o.feature);
            out.insert(n.feature, o.feature);
        }
    }
    out
}

impl Document {
    /// What changes in this part when the result feature `at` is of is made
    /// again: `before` is [`Document::before_result`], `after` the same with
    /// what the script then made in it. The error says in words why it
    /// cannot take the place of the old one.
    pub fn result_change(
        &self,
        at: FeatureId,
        before: &Document,
        after: &Document,
    ) -> Result<ResultChange, String> {
        let old = self
            .plugin_result(at)
            .ok_or("this feature is of no plugin any more")?;
        let new = (after.state.plugin_results.last())
            .filter(|_| after.state.plugin_results.len() > before.state.plugin_results.len())
            .ok_or("the plugin made nothing with these values")?;
        let partner = partners(&old.made, &new.made);
        let id = |id: FeatureId| partner.get(&id).copied().unwrap_or(id);
        let mut out = ResultChange {
            at,
            result: PluginResult::default(),
            features: Vec::new(),
            gone: Vec::new(),
            graphics: Vec::new(),
            user: Vec::new(),
            relations: Vec::new(),
            gone_parameters: Vec::new(),
            next_id: after.state.next_id,
            next_parameter: after.state.parameters.next_id,
        };
        self.others_changed(before, after, &id, &mut out)?;
        let mut last = None;
        for f in &after.state.features {
            if new.holds(f.id) {
                out.features.push(self.placed(f, old, after, &id, last));
                let look = after.state.graphics.of(f.id);
                let own = self.state.graphics.of(id(f.id));
                let given = old.made.iter().find(|m| m.feature == id(f.id));
                // A look the user gave stays.
                let users =
                    self.feature(id(f.id)).is_some() && given.is_some_and(|m| m.look != own);
                if !users && look != own {
                    out.graphics.push((id(f.id), look));
                }
            }
            last = Some(f.id);
        }
        out.gone = self.no_longer_made(old, &out)?;
        out.result = PluginResult {
            made: (new.made.iter())
                .map(|m| MadeFeature {
                    feature: id(m.feature),
                    ..m.clone()
                })
                .collect(),
            ..new.clone()
        };
        out.result.made.sort_by_key(|m| m.feature);
        self.parameters_changed(old, before, after, &id, &mut out)?;
        Ok(out)
    }

    /// The new feature `f` as it goes into this part; `last` stands before
    /// it in the copy.
    fn placed(
        &self,
        f: &Feature,
        old: &PluginResult,
        after: &Document,
        id: &dyn Fn(FeatureId) -> FeatureId,
        last: Option<FeatureId>,
    ) -> Placed {
        let mut feature = f.clone();
        feature.id = id(f.id);
        feature.kind.remap_ids(&mut |f| id(f));
        let own = self.feature(feature.id);
        if let Some(own) = own {
            // What the user did to the feature itself stays.
            feature.hidden = own.hidden;
            feature.deactivated = own.deactivated;
            feature.extra = own.extra.clone();
            let given = old.made.iter().find(|m| m.feature == own.id);
            let renamed = given.is_some_and(|m| m.name != own.name);
            if renamed || counted(&feature) || self.name_taken(&feature, old) {
                feature.name.clone_from(&own.name);
            }
            keep_numbers(&own.kind, &mut feature.kind);
        }
        let container = f.kind.is_container();
        let home = |doc: &Document, f| doc.container_of(f);
        let there =
            own.is_some() && (container || home(self, feature.id) == home(after, f.id).map(id));
        let at = match last.filter(|_| !container) {
            _ if there => Place::Same,
            Some(before) => Place::After(id(before)),
            None => Place::End,
        };
        Placed { feature, at }
    }

    fn name_taken(&self, f: &Feature, old: &PluginResult) -> bool {
        let mut others = self.state.features.iter().filter(|o| !old.holds(o.id));
        others.any(|o| o.name == f.name)
    }

    /// Features that are not of the result and that the script changed.
    fn others_changed(
        &self,
        before: &Document,
        after: &Document,
        id: &dyn Fn(FeatureId) -> FeatureId,
        out: &mut ResultChange,
    ) -> Result<(), String> {
        for f in &before.state.features {
            let Some(now) = after.feature(f.id) else {
                return Err(format!(
                    "the plugin deletes {}, which is not its own",
                    f.name
                ));
            };
            let Some(own) = self.feature(f.id).filter(|_| now.kind != f.kind) else {
                continue;
            };
            let mut feature = own.clone();
            feature.kind = now.kind.clone();
            feature.kind.remap_ids(&mut |f| id(f));
            out.features.push(Placed {
                feature,
                at: Place::Same,
            });
        }
        Ok(())
    }

    /// The old features no new one stands for. None may go while something
    /// else needs it.
    fn no_longer_made(
        &self,
        old: &PluginResult,
        out: &ResultChange,
    ) -> Result<Vec<FeatureId>, String> {
        let again = |id: FeatureId| out.features.iter().any(|p| p.feature.id == id);
        let there = old.made.iter().map(|m| m.feature);
        let gone: Vec<FeatureId> = there
            .filter(|&id| self.feature(id).is_some() && !again(id))
            .collect();
        for &g in &gone {
            let mut users = self.users_of(g);
            users.extend(self.members(g));
            if let Some(user) = users.into_iter().find(|&u| !old.holds(u)) {
                let name = |id| self.feature(id).map_or("", |f| f.name.as_str());
                return Err(format!(
                    "{} needs {}, which the plugin does not make with these values",
                    name(user),
                    name(g)
                ));
            }
        }
        Ok(gone)
    }

    fn parameters_changed(
        &self,
        old: &PluginResult,
        before: &Document,
        after: &Document,
        id: &dyn Fn(FeatureId) -> FeatureId,
        out: &mut ResultChange,
    ) -> Result<(), String> {
        let (now, then) = (&after.state.parameters, &before.state.parameters);
        let table = &self.state.parameters;
        let more = now.tables.len() > then.tables.len()
            || now.rules.len() > then.rules.len()
            || now.checks.len() > then.checks.len();
        if more {
            return Err(
                "the plugin makes tables, rules or checks, which cannot be made again in place"
                    .into(),
            );
        }
        // A parameter of the same name stands for the old one.
        let own = |p: &&UserParam| old.holds_parameter(p.id);
        let given = |id| old.parameters.iter().find(move |m| m.id == id);
        let mut names: BTreeMap<ParamId, &str> = BTreeMap::new();
        let mut ids: BTreeMap<ParamId, ParamId> = BTreeMap::new();
        for p in &now.user {
            let was = then.user(p.id);
            if was == Some(p) {
                continue;
            }
            // It may have another name by now, which stays.
            let was_named = |o: &UserParam| given(o.id).is_some_and(|m| m.name == p.name);
            let mut olds = table.user.iter().filter(own);
            let twin = olds.clone().find(|o| was_named(o));
            let twin = twin.or_else(|| olds.find(|o| o.name == p.name));
            let twin = twin.filter(|_| was.is_none());
            let to = twin.map_or(p.id, |o| o.id);
            ids.insert(p.id, to);
            names.insert(to, &p.name);
            let renamed = twin.filter(|o| given(o.id).is_some_and(|m| m.name != o.name));
            out.user.push(UserParam {
                id: to,
                name: renamed.map_or(&p.name, |o| &o.name).clone(),
                ..p.clone()
            });
        }
        let refs = |r: &ParamRef| match r {
            ParamRef::Feature { feature, path } => ParamRef::feature(id(*feature), path.clone()),
            ParamRef::User(p) => ParamRef::User(ids.get(p).copied().unwrap_or(*p)),
        };
        for r in &now.relations {
            if then.relation(r.id) == Some(r) {
                continue;
            }
            let formula = expr::parse(&r.formula, &|_| None);
            let formula = formula.map_err(|_| format!("the formula {} cannot be read", r.name))?;
            let target = refs(&r.target);
            let twin = table.relation_of(&target);
            out.relations.push(Relation {
                id: twin.map_or(r.id, |t| t.id),
                name: twin.map_or(&r.name, |t| &t.name).clone(),
                formula: formula.map_refs(&refs).print(&expr::stored_ref),
                target,
                ..r.clone()
            });
        }
        let kept = |id: &ParamId| {
            out.user.iter().any(|p| p.id == *id) || out.relations.iter().any(|r| r.id == *id)
        };
        let gone = old.parameters.iter().map(|m| m.id).filter(|p| !kept(p));
        let gone: Vec<ParamId> = gone.collect();
        for &g in &gone {
            let mut readers = table.readers_of(&ParamRef::User(g)).into_iter();
            if let Some(r) = readers.find(|r| !old.holds_parameter(*r)) {
                let name = table.relation(r).map_or("", |r| r.name.as_str());
                return Err(format!(
                    "{name} reads a parameter the plugin does not make with these values"
                ));
            }
        }
        out.gone_parameters = gone;
        let user = out.user.iter().filter(|p| then.user(p.id).is_none());
        let user = user.map(|p| MadeParameter::new(p.id, names.get(&p.id).unwrap_or(&&*p.name)));
        let relations = out.relations.iter();
        let relations = relations.filter(|r| then.relation(r.id).is_none());
        let relations = relations.map(|r| MadeParameter::new(r.id, &r.name));
        out.result.parameters = user.chain(relations).collect();
        Ok(())
    }

    /// Carries out `change`. When the part would not hold together, it stays
    /// as it was and the error says why.
    pub fn apply_change(&mut self, change: &ResultChange) -> Result<(), String> {
        let mut results = self.state.plugin_results.iter();
        let Some(at) = results.position(|r| r.holds(change.at)) else {
            return Err("the part has no such result of a plugin".into());
        };
        let mut doc = self.without_history();
        for p in &change.features {
            let id = p.feature.id;
            let index = match p.at {
                Place::Same => doc.index(id),
                Place::After(before) => {
                    doc.state.features.retain(|f| f.id != id);
                    doc.index(before).map(|i| i + 1)
                }
                Place::End => {
                    doc.state.features.retain(|f| f.id != id);
                    Some(doc.state.features.len())
                }
            };
            let index = index.ok_or("the place of a feature is not there any more")?;
            match p.at {
                Place::Same => doc.state.features[index] = p.feature.clone(),
                _ => doc.state.features.insert(index, p.feature.clone()),
            }
        }
        doc.state.plugin_results[at] = change.result.clone();
        for &id in change.gone.iter().rev() {
            doc.delete_with(id, false);
        }
        for (id, graphics) in &change.graphics {
            doc.state.graphics.set(*id, *graphics);
        }
        let table = &mut doc.state.parameters;
        let gone = |id: ParamId| change.gone_parameters.contains(&id);
        table.user.retain(|p| !gone(p.id));
        table.relations.retain(|r| !gone(r.id));
        for p in &change.user {
            match table.user.iter_mut().find(|o| o.id == p.id) {
                Some(own) => own.clone_from(p),
                None => table.user.push(p.clone()),
            }
        }
        for r in &change.relations {
            match table.relations.iter_mut().find(|o| o.id == r.id) {
                Some(own) => own.clone_from(r),
                None => table.relations.push(r.clone()),
            }
        }
        table.next_id = table.next_id.max(change.next_parameter);
        doc.state.next_id = doc.state.next_id.max(change.next_id);
        // How they are now, with the ids they have here.
        let mut result = change.result.clone();
        doc.note_states(&mut result);
        let mut results = doc.state.plugin_results.iter_mut();
        if let Some(kept) = results.find(|r| **r == change.result) {
            *kept = result;
        }
        doc.check().map_err(|p| p.text(crate::i18n::Lang::En))?;
        self.state = doc.state;
        Ok(())
    }
}

/// Was the name given by the program, `Pad.7`?
fn counted(f: &Feature) -> bool {
    let rest = f.name.strip_prefix(f.kind.base_name());
    let number = rest.and_then(|r| r.strip_prefix('.'));
    number.is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// The constraints of a sketch made again have the numbers they had: a
/// formula and a label know them by it.
fn keep_numbers(old: &FeatureKind, new: &mut FeatureKind) {
    let (FeatureKind::Sketch(old), FeatureKind::Sketch(new)) = (old, new) else {
        return;
    };
    let kind = std::mem::discriminant::<crate::sketch::ConstraintKind>;
    for c in &mut new.constraints {
        let same = |o: &&crate::sketch::Constraint| o.id == c.id && kind(&o.kind) == kind(&c.kind);
        if let Some(own) = old.constraints.iter().find(same) {
            c.number = own.number;
        }
    }
}
