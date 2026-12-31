// SPDX-License-Identifier: AGPL-3.0-or-later
//! What values a user parameter may hold (docs/design/general-options.md,
//! "Parameters"): a smallest and a greatest value, a list of allowed values. A
//! value typed outside is refused with the reason; one a formula, table or rule
//! gives is an error of what drives it.

use super::expr::FormulaError;
use super::{ParamError, ParamId, ParamKind, ParamRef};
use crate::doc::Document;
use crate::i18n::{tr, Lang};
use serde::{Deserialize, Serialize};

/// The limits of a user parameter, in its stored unit (mm, radians).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ParamLimits {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    /// The only values it may have, when not empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub values: Vec<f64>,
    /// It keeps the value it has until it is unlocked.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub locked: bool,
}

/// How a value breaks a limit.
#[derive(Clone, Debug, PartialEq)]
pub enum LimitBreak {
    Below(f64, f64, ParamKind),
    Above(f64, f64, ParamKind),
    NotListed(f64, ParamKind),
    /// The parameter of this name is locked.
    Locked(String),
}

/// Two values that are the same but for rounding.
fn same(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * (1.0 + a.abs().max(b.abs()))
}

impl ParamLimits {
    pub fn is_empty(&self) -> bool {
        *self == ParamLimits::default()
    }

    /// Whether the parameter may be `v`.
    pub fn check(&self, v: f64, kind: ParamKind) -> Result<(), LimitBreak> {
        match (self.min, self.max) {
            (Some(min), _) if v < min && !same(v, min) => {
                return Err(LimitBreak::Below(v, min, kind))
            }
            (_, Some(max)) if v > max && !same(v, max) => {
                return Err(LimitBreak::Above(v, max, kind))
            }
            _ => {}
        }
        if !self.values.is_empty() && !self.values.iter().any(|x| same(*x, v)) {
            return Err(LimitBreak::NotListed(v, kind));
        }
        Ok(())
    }

    /// The allowed value nearest to `v`; `None` when the limits allow none.
    fn nearest(&self, v: f64) -> Option<f64> {
        let within = |x: &f64| {
            self.min.is_none_or(|m| *x >= m || same(*x, m))
                && self.max.is_none_or(|m| *x <= m || same(*x, m))
        };
        if self.values.is_empty() {
            let x = self.max.map_or(v, |m| v.min(m));
            return Some(self.min.map_or(x, |m| x.max(m))).filter(within);
        }
        let values = self.values.iter().copied().filter(within);
        values.min_by(|a, b| (a - v).abs().total_cmp(&(b - v).abs()))
    }
}

impl LimitBreak {
    pub fn text(&self, lang: Lang) -> String {
        let value = |v: f64, kind: ParamKind| {
            let num = |v: f64| crate::command::number_text(v, 6);
            match kind {
                ParamKind::Angle => format!("{} deg", num(v.to_degrees())),
                ParamKind::Length => format!("{} mm", num(v)),
                ParamKind::Area => format!("{} mm\u{b2}", num(v)),
                ParamKind::Volume => format!("{} mm\u{b3}", num(v)),
                ParamKind::Mass => format!("{} kg", num(v)),
                ParamKind::Force => format!("{} N", num(v)),
                _ => num(v),
            }
        };
        let two = |key: &str, v, limit, kind| {
            tr(lang, key)
                .replacen("{}", &value(v, kind), 1)
                .replacen("{}", &value(limit, kind), 1)
        };
        match self {
            &LimitBreak::Below(v, min, kind) => two("fx_err_below", v, min, kind),
            &LimitBreak::Above(v, max, kind) => two("fx_err_above", v, max, kind),
            &LimitBreak::NotListed(v, kind) => {
                tr(lang, "fx_err_not_listed").replacen("{}", &value(v, kind), 1)
            }
            LimitBreak::Locked(name) => tr(lang, "fx_err_locked").replacen("{}", name, 1),
        }
    }
}

impl Document {
    /// Whether `target` may be `v` ([`ParamLimits::check`]); a feature's
    /// number has no limits of its own here.
    pub(super) fn check_limits(&self, target: &ParamRef, v: f64) -> Result<(), FormulaError> {
        let ParamRef::User(id) = target else {
            return Ok(());
        };
        match self.state.parameters.user(*id) {
            Some(p) if p.limits.locked && !same(v, p.value) => {
                Err(FormulaError::Limit(LimitBreak::Locked(p.name.clone())))
            }
            Some(p) => p.limits.check(v, p.kind).map_err(FormulaError::Limit),
            None => Ok(()),
        }
    }

    /// Gives a user parameter its limits. A value of its own that they do
    /// not allow becomes the nearest they do; limits that allow no value at
    /// all are refused.
    pub fn set_param_limits(&mut self, id: ParamId, limits: ParamLimits) -> Result<(), ParamError> {
        let target = ParamRef::User(id);
        let label = self.param_label(&target);
        let numbers = limits.min.iter().chain(&limits.max).chain(&limits.values);
        if numbers.clone().any(|v| !v.is_finite()) {
            return Err(ParamError::BadValue);
        }
        let user = &mut self.state.parameters.user;
        let Some(p) = user.iter_mut().find(|p| p.id == id) else {
            return Err(ParamError::Unknown(label));
        };
        let Some(nearest) = limits.nearest(p.value) else {
            return Err(ParamError::Refused("fx_err_limits", label));
        };
        let allowed = limits.check(p.value, p.kind).is_ok();
        p.limits = limits;
        let driven = self.state.parameters.relation_of(&target).is_some();
        if !allowed && !driven && self.refuse_table_or_rule(&target).is_ok() {
            return self.set_param_value(&target, nearest);
        }
        self.apply_relations();
        Ok(())
    }

    pub fn set_param_comment(&mut self, id: ParamId, text: &str) -> Result<(), ParamError> {
        let user = &mut self.state.parameters.user;
        match user.iter_mut().find(|p| p.id == id) {
            Some(p) => {
                p.comment = text.trim().to_owned();
                Ok(())
            }
            None => Err(ParamError::Unknown(format!("#{}", id.0))),
        }
    }

    /// Moves a user parameter one place up or down in the tree and the
    /// lists; at the end nothing happens.
    pub fn move_param(&mut self, id: ParamId, up: bool) {
        let user = &mut self.state.parameters.user;
        if let Some(i) = user.iter().position(|p| p.id == id) {
            let to = if up { i.wrapping_sub(1) } else { i + 1 };
            if to < user.len() {
                user.swap(i, to);
            }
        }
    }

    /// Lets the formula that drives `target` rest (the value stays and can
    /// be typed again only when the formula is removed), or work again.
    pub fn set_formula_active(&mut self, target: &ParamRef, on: bool) -> Result<(), ParamError> {
        let relations = &mut self.state.parameters.relations;
        if let Some(r) = relations.iter_mut().find(|r| &r.target == target) {
            r.deactivated = !on;
            self.apply_relations();
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sheet_thickness_from_a_list_and_a_width_in_a_range() {
        let mut doc = Document::default();
        let t = doc.add_user_param(ParamKind::Length, Some("T"), 0.0);
        let w = doc.add_user_param(ParamKind::Length, Some("W"), 80.0);
        let (t, w) = (t.unwrap(), w.unwrap());
        let gauges = ParamLimits {
            values: vec![0.8, 1.0, 1.5, 2.0, 3.0],
            ..Default::default()
        };
        // The value follows to the nearest one allowed.
        doc.set_param_limits(t, gauges).unwrap();
        let value = |doc: &Document, id| doc.param_value(&ParamRef::User(id)).unwrap().0;
        assert_eq!(value(&doc, t), 0.8);
        doc.set_param_value(&ParamRef::User(t), 2.0).unwrap();
        let refused = doc.set_param_value(&ParamRef::User(t), 2.5);
        assert!(matches!(
            refused,
            Err(ParamError::Formula(FormulaError::Limit(
                LimitBreak::NotListed(..)
            )))
        ));
        assert_eq!(value(&doc, t), 2.0);
        // A formula that leaves the range is refused, and one that comes to
        // leave it is an error of the formula.
        let range = ParamLimits {
            min: Some(20.0),
            max: Some(120.0),
            ..Default::default()
        };
        doc.set_param_limits(w, range).unwrap();
        let width = ParamRef::User(w);
        assert!(doc.set_formula(&width, "T * 100").is_err());
        doc.set_formula(&width, "T * 40").unwrap();
        assert_eq!(value(&doc, w), 80.0);
        doc.set_param_value(&ParamRef::User(t), 3.0).unwrap();
        assert_eq!(value(&doc, w), 120.0);
        doc.set_param_limits(
            w,
            ParamLimits {
                max: Some(100.0),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(doc.relation_errors().len(), 1);
        // At rest it drives nothing.
        doc.set_formula_active(&width, false).unwrap();
        assert!(doc.relation_errors().is_empty());
        // Limits nothing fits into.
        let none = ParamLimits {
            min: Some(5.0),
            max: Some(4.0),
            ..Default::default()
        };
        assert!(doc.set_param_limits(t, none).is_err());
        // Order.
        doc.move_param(w, true);
        assert_eq!(doc.state.parameters.user[0].id, w);
        doc.move_param(w, true);
        assert_eq!(doc.state.parameters.user[0].id, w);
    }
}
