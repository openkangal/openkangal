// SPDX-License-Identifier: AGPL-3.0-or-later
//! Reading and writing parameters whatever they hold (docs/design/values.md):
//! numbers, yes and no, texts, choices; the list of choices, and which user
//! parameters are important and in which folder they stand.

use super::expr::FormulaError;
use super::limits::LimitBreak;
use super::value::{offered, Held, Val};
use super::{ParamError, ParamId, ParamKind, ParamRef, ParamRow, Parameters, UserParam};
use crate::doc::{Document, FeatureId, FeatureKind};

impl Parameters {
    /// The user parameters as people look for them: the important ones first,
    /// then those in no folder, then folder by folder.
    pub fn in_order(&self) -> Vec<&UserParam> {
        let mut folders: Vec<&str> = Vec::new();
        for p in &self.user {
            if !p.folder.is_empty() && !folders.contains(&p.folder.as_str()) {
                folders.push(&p.folder);
            }
        }
        let place = |p: &&UserParam| match (p.shown, p.folder.is_empty()) {
            (true, _) => 0,
            (false, true) => 1,
            _ => 2 + folders.iter().position(|f| *f == p.folder).unwrap_or(0),
        };
        let mut out: Vec<&UserParam> = self.user.iter().collect();
        out.sort_by_key(place);
        out
    }
}

impl Document {
    /// What `r` holds and its kind.
    pub fn param_held(&self, r: &ParamRef) -> Option<(Held, ParamKind)> {
        if let ParamRef::User(id) = r {
            let p = self.state.parameters.user(*id)?;
            return Some((Held::of(p.kind, p.value, &p.text), p.kind));
        }
        let (v, kind) = self.param_value(r)?;
        Some((Held::of(kind, v, ""), kind))
    }

    /// The choices of a user parameter of that kind; else none.
    pub fn choices_of(&self, r: &ParamRef) -> &[String] {
        match r {
            ParamRef::User(id) => {
                let p = self.state.parameters.user(*id);
                p.map_or(&[], |p| p.options.as_slice())
            }
            ParamRef::Feature { .. } => &[],
        }
    }

    /// `held` as a formula goes on with it when `r` holds it.
    pub(super) fn val_of(&self, r: &ParamRef, held: Held, kind: ParamKind) -> Val {
        Val::new(held, kind, self.choices_of(r))
    }

    /// [`Document::known_value`] whatever `r` holds.
    pub fn known_val(&self, r: &ParamRef) -> Result<Val, FormulaError> {
        if let Some(why) = self.not_known(r) {
            return Err(why);
        }
        let (held, kind) = self
            .param_held(r)
            .ok_or_else(|| FormulaError::Missing(self.param_label(r)))?;
        Ok(self.val_of(r, held, kind))
    }

    /// Whether `target` may hold `held` ([`Document::check_limits`]).
    pub(super) fn check_held(&self, target: &ParamRef, held: &Held) -> Result<(), FormulaError> {
        let words = match held {
            Held::Number(v) => return self.check_limits(target, *v),
            Held::Truth(_) => return self.check_limits(target, held.number()),
            Held::Text(t) | Held::Choice(t) => t,
        };
        let ParamRef::User(id) = target else {
            return Ok(());
        };
        let Some(p) = self.state.parameters.user(*id) else {
            return Ok(());
        };
        if p.limits.locked && p.text != *words {
            return Err(FormulaError::Limit(LimitBreak::Locked(p.name.clone())));
        }
        match held {
            Held::Choice(key) => offered(key, &p.options),
            _ => Ok(()),
        }
    }

    /// Gives a parameter a plain value of any kind, as
    /// [`Document::set_param_value`] does with a number.
    pub fn set_param_held(&mut self, target: &ParamRef, held: &Held) -> Result<(), ParamError> {
        let kind = self
            .param_value(target)
            .ok_or_else(|| ParamError::Unknown(self.param_label(target)))?
            .1;
        let words = match (held, kind) {
            (Held::Number(v), kind) if kind.is_number() => return self.set_param_value(target, *v),
            (Held::Truth(_), ParamKind::Truth) => {
                return self.set_param_value(target, held.number())
            }
            (Held::Text(t), ParamKind::Text) | (Held::Choice(t), ParamKind::Choice) => t.clone(),
            _ => return Err(ParamError::BadValue),
        };
        if self.state.parameters.relation_of(target).is_some() {
            return Err(ParamError::Driven(self.param_label(target)));
        }
        self.refuse_table_or_rule(target)?;
        self.check_held(target, held)?;
        if let ParamRef::User(id) = target {
            let user = &mut self.state.parameters.user;
            if let Some(p) = user.iter_mut().find(|p| p.id == *id) {
                p.text = words;
            }
        }
        self.apply_relations();
        Ok(())
    }

    fn own_param(&mut self, id: ParamId) -> Result<&mut UserParam, ParamError> {
        let mut user = self.state.parameters.user.iter_mut();
        user.find(|p| p.id == id)
            .ok_or_else(|| ParamError::Unknown(format!("#{}", id.0)))
    }

    /// Gives a choice its list. A choice that is on it no longer becomes the
    /// first one, unless something sets it.
    pub fn set_param_options(
        &mut self,
        id: ParamId,
        options: Vec<String>,
    ) -> Result<(), ParamError> {
        let mut list: Vec<String> = Vec::new();
        for o in options.iter().map(|o| o.trim()).filter(|o| !o.is_empty()) {
            if !list.iter().any(|l| l == o) {
                list.push(o.to_owned());
            }
        }
        let target = ParamRef::User(id);
        let is_set = self.driver_of(&target).is_some();
        let p = self.own_param(id)?;
        if p.kind != ParamKind::Choice {
            return Err(ParamError::Refused("fx_err_no_choice", p.name.clone()));
        }
        let Some(first) = list.first() else {
            return Err(ParamError::Refused("fx_err_no_options", p.name.clone()));
        };
        if !is_set && !list.contains(&p.text) {
            if p.limits.locked {
                let name = p.name.clone();
                return Err(FormulaError::Limit(LimitBreak::Locked(name)).into());
            }
            p.text = first.clone();
        }
        p.options = list;
        self.apply_relations();
        Ok(())
    }

    /// Marks a user parameter as important: it stands on top of the lists.
    pub fn set_param_shown(&mut self, id: ParamId, on: bool) -> Result<(), ParamError> {
        self.own_param(id)?.shown = on;
        Ok(())
    }

    /// Puts a user parameter into the folder of this name; an empty name
    /// takes it out.
    pub fn set_param_folder(&mut self, id: ParamId, folder: &str) -> Result<(), ParamError> {
        self.own_param(id)?.folder = folder.trim().to_owned();
        Ok(())
    }

    /// The reading of a kept measure at `path`.
    pub(super) fn reading_value(
        &self,
        r: &ParamRef,
        kind: &FeatureKind,
        path: &str,
    ) -> Option<(f64, ParamKind)> {
        let FeatureKind::Measure(def) = kind else {
            return None;
        };
        let of = crate::measure::readings::kind_of(path)?;
        let id = r.feature_id()?;
        let v = def.values.get(path).copied();
        Some((v.or_else(|| self.readings.value(id, path))?, of))
    }

    /// What kept measure `id` gives, as parameters nothing sets.
    pub(super) fn reading_rows(&self, id: FeatureId) -> Vec<ParamRow> {
        let of = |path: &'static str| {
            let target = ParamRef::feature(id, path);
            let (value, kind) = self.param_value(&target)?;
            Some(ParamRow {
                name: self.param_label(&target),
                kind,
                value,
                text: String::new(),
                relation: None,
                user: false,
                known: self.not_known(&target).is_none(),
                target,
            })
        };
        crate::measure::readings::paths().filter_map(of).collect()
    }
}
