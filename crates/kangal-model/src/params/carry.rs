// SPDX-License-Identifier: AGPL-3.0-or-later
//! Formulas that go with what is copied into another document
//! (docs/design/parameters.md, "Copied into another document"): the user
//! parameters they read come along, with the formulas of those. A user
//! parameter the other document has by the same name and type is used there
//! instead of a second one.

use super::{expr, ParamId, ParamRef, Relation, UserParam};
use crate::doc::{Document, FeatureId};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// A user parameter that formulas of a copy read, and its own formula.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Carried {
    pub param: UserParam,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relation: Option<Relation>,
}

/// What a paste into this document does to the formulas of the copy, when it
/// is worth telling: an i18n key and what fills its `{}`.
pub type CarryNote = (&'static str, String);

impl Document {
    /// The user parameters `relations` read, directly or through the formula
    /// of another one.
    pub(crate) fn carried_by(&self, relations: &[Relation]) -> Vec<Carried> {
        let table = &self.state.parameters;
        let mut out: Vec<Carried> = Vec::new();
        let mut open: Vec<ParamRef> = relations.iter().flat_map(Relation::reads).collect();
        while let Some(r) = open.pop() {
            // A cost is of this part alone.
            if self.costing_of(&r).is_some() {
                continue;
            }
            let ParamRef::User(id) = r else { continue };
            if out.iter().any(|c| c.param.id == id) {
                continue;
            }
            let Some(param) = table.user(id).cloned() else {
                continue;
            };
            let relation = table.relation_of(&r).cloned();
            open.extend(relation.iter().flat_map(Relation::reads));
            out.push(Carried { param, relation });
        }
        // In the order they have in their document.
        out.sort_by_key(|c| table.user.iter().position(|p| p.id == c.param.id));
        out
    }

    /// The parameter of this document that stands for a carried one.
    fn namesake(&self, p: &UserParam) -> Option<&UserParam> {
        let mut user = self.state.parameters.user.iter();
        user.find(|q| q.name == p.name && q.kind == p.kind)
    }

    /// What to tell about pasting `relations` with `carried` here, `copied`
    /// being the features that come along: a parameter here has another
    /// value than its namesake, or a formula reads what is not copied.
    pub fn carry_note(
        &self,
        relations: &[Relation],
        carried: &[Carried],
        copied: &[FeatureId],
    ) -> Option<CarryNote> {
        let differs = carried.iter().find(|c| {
            (self.namesake(&c.param))
                .is_some_and(|q| (q.value - c.param.value).abs() > 1.0e-9 || q.text != c.param.text)
        });
        if let Some(c) = differs {
            return Some(("note_paste_parameter", c.param.name.clone()));
        }
        let own = carried.iter().filter_map(|c| c.relation.as_ref());
        let outside = (relations.iter().chain(own)).filter(|r| {
            let mut reads = r.reads().into_iter();
            reads.any(|p| match p {
                ParamRef::Feature { feature, .. } => !copied.contains(&feature),
                ParamRef::User(id) => carried.iter().all(|c| c.param.id != id),
            })
        });
        match outside.count() {
            0 => None,
            n => Some(("note_paste_formulas_left", n.to_string())),
        }
    }

    /// Paste into another document: the copies (`copy_of`) get the formulas
    /// that drove their originals, and this document the parameters those
    /// read. A formula that reads what was not copied is left out; the value
    /// it gave stays.
    pub(crate) fn paste_carried(
        &mut self,
        relations: &[Relation],
        carried: &[Carried],
        copy_of: &dyn Fn(FeatureId) -> Option<FeatureId>,
    ) {
        let mut ids: HashMap<ParamId, ParamId> = HashMap::new();
        let mut fresh = Vec::new();
        for c in carried {
            if let Some(q) = self.namesake(&c.param) {
                ids.insert(c.param.id, q.id);
                continue;
            }
            let p = &c.param;
            let made = self
                .add_user_param(p.kind, Some(&p.name), p.value)
                .or_else(|_| self.add_user_param(p.kind, None, p.value));
            let Ok(id) = made else { continue };
            let user = &mut self.state.parameters.user;
            if let Some(q) = user.iter_mut().find(|q| q.id == id) {
                q.text = p.text.clone();
                q.options = p.options.clone();
                q.shown = p.shown;
                q.folder = p.folder.clone();
                q.comment = p.comment.clone();
                q.limits = p.limits.clone();
                q.extra = p.extra.clone();
            }
            ids.insert(p.id, id);
            fresh.extend(c.relation.as_ref());
        }
        let remap = |r: &ParamRef| match r {
            ParamRef::Feature { feature, path } => {
                copy_of(*feature).map(|f| ParamRef::feature(f, path.clone()))
            }
            ParamRef::User(id) => ids.get(id).copied().map(ParamRef::User),
        };
        for r in fresh.into_iter().chain(relations) {
            let Some(target) = remap(&r.target) else {
                continue;
            };
            let Ok(e) = expr::parse(&r.formula, &|_| None) else {
                continue;
            };
            if self.param_value(&target).is_none()
                || self.state.parameters.relation_of(&target).is_some()
                || e.refs().iter().any(|p| remap(p).is_none())
            {
                continue;
            }
            let formula = e
                .map_refs(&|p| remap(p).unwrap_or_else(|| p.clone()))
                .print(&expr::stored_ref);
            let table = &mut self.state.parameters;
            let id = table.take_id();
            let name = table.next_name("Formula");
            table.relations.push(Relation {
                id,
                name,
                target,
                formula,
                deactivated: r.deactivated,
                extra: r.extra.clone(),
            });
        }
    }
}
