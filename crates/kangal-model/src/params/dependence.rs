// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a parameter is computed from and what follows it, through formulas,
//! design tables and rules; and what another value would change
//! (docs/design/parameters.md, "Knowledge Inspector").

use super::{ParamError, ParamRef, ParamRow};
use crate::doc::Document;

/// One parameter another value would change: its row as it is, and its value
/// then.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub now: ParamRow,
    pub then: f64,
}

impl Document {
    /// The parameters `r` is computed from (`forward` false) or that are
    /// computed from it, the nearest first, each with its distance (1: read
    /// directly).
    pub fn dependent_params(&self, r: &ParamRef, forward: bool) -> Vec<(ParamRef, usize)> {
        let pairs = self.param_dependences();
        let mut out: Vec<(ParamRef, usize)> = Vec::new();
        let mut layer = vec![r.clone()];
        for distance in 1.. {
            let mut next = Vec::new();
            for (target, reads) in &pairs {
                let found: Vec<&ParamRef> = match forward {
                    true if reads.iter().any(|p| layer.contains(p)) => vec![target],
                    false if layer.contains(target) => reads.iter().collect(),
                    _ => Vec::new(),
                };
                for p in found {
                    let known = p == r || out.iter().any(|o| &o.0 == p) || next.contains(p);
                    if !known {
                        next.push(p.clone());
                    }
                }
            }
            if next.is_empty() {
                break;
            }
            out.extend(next.iter().map(|p| (p.clone(), distance)));
            layer = next;
        }
        out
    }

    /// What would change if `target` were `value`; this document stays as it
    /// is. Refused as typing the value would be.
    pub fn what_if(&self, target: &ParamRef, value: f64) -> Result<Vec<Change>, ParamError> {
        let mut trial = self.without_history();
        trial.set_param_value(target, value)?;
        if let Some((_, why)) = trial.relation_errors().into_iter().next() {
            return Err(why.into());
        }
        Ok(self
            .param_rows()
            .into_iter()
            .filter_map(|now| {
                let then = trial.param_value(&now.target)?.0;
                let same = (then - now.value).abs() <= 1.0e-9 * now.value.abs().max(1.0);
                (!same).then_some(Change { now, then })
            })
            .collect())
    }

    /// Makes `targets`, parameters of one type, equal from now on: a new user
    /// parameter with the value of the first drives them all (the
    /// Equivalent Dimensions). Refused when something drives one already.
    pub fn make_equal(
        &mut self,
        targets: &[ParamRef],
        name: Option<&str>,
        value: f64,
    ) -> Result<super::ParamId, ParamError> {
        let first = targets.first().ok_or(ParamError::BadValue)?;
        let (_, kind) = self
            .param_value(first)
            .ok_or_else(|| ParamError::Unknown(self.param_label(first)))?;
        for t in targets {
            if let Some(by) = self.driver_of(t) {
                return Err(ParamError::DrivenBy(self.param_label(t), by.name));
            }
            if self.param_value(t).is_none_or(|v| v.1 != kind) {
                return Err(ParamError::Refused("equal_err_kind", self.param_label(t)));
            }
        }
        let id = match name {
            Some(n) => self.add_user_param(kind, Some(n), value)?,
            None => {
                let name = self.state.parameters.next_name("EquivalentDimensions");
                self.add_user_param(kind, Some(&name), value)?
            }
        };
        let reads = super::expr::Expr::Ref(ParamRef::User(id));
        for t in targets {
            self.set_formula_expr(t, &reads)?;
        }
        Ok(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::ParamKind;

    #[test]
    fn a_width_and_what_follows_it() {
        let mut doc = Document::default();
        let mut add = |name, v| {
            let id = doc.add_user_param(ParamKind::Length, Some(name), v);
            ParamRef::User(id.unwrap())
        };
        let (w, half, quarter, other) = (
            add("W", 80.0),
            add("Half", 1.0),
            add("Quarter", 1.0),
            add("Other", 5.0),
        );
        doc.set_formula(&half, "W / 2").unwrap();
        doc.set_formula(&quarter, "Half / 2").unwrap();
        assert_eq!(
            doc.dependent_params(&w, true),
            vec![(half.clone(), 1), (quarter.clone(), 2)]
        );
        assert_eq!(
            doc.dependent_params(&quarter, false),
            vec![(half.clone(), 1), (w.clone(), 2)]
        );
        assert!(doc.dependent_params(&other, true).is_empty());
        let before = doc.state.clone();
        let changes = doc.what_if(&w, 100.0).unwrap();
        let then: Vec<f64> = changes.iter().map(|c| c.then).collect();
        assert_eq!(then, [100.0, 50.0, 25.0]);
        assert_eq!(doc.state, before);
        assert!(doc.what_if(&half, 3.0).is_err(), "a formula drives it");
        // Two made equal follow the one parameter; a driven one is refused.
        let id = doc
            .make_equal(&[w.clone(), other.clone()], None, 60.0)
            .unwrap();
        let value = |doc: &Document, r: &ParamRef| doc.param_value(r).unwrap().0;
        assert_eq!((value(&doc, &w), value(&doc, &other)), (60.0, 60.0));
        doc.set_param_value(&ParamRef::User(id), 40.0).unwrap();
        assert_eq!((value(&doc, &quarter), value(&doc, &other)), (10.0, 40.0));
        assert!(doc.make_equal(&[quarter, other], None, 1.0).is_err());
    }

    #[test]
    fn a_locked_parameter_keeps_its_value() {
        let mut doc = Document::default();
        let id = doc
            .add_user_param(ParamKind::Length, Some("Bore"), 12.0)
            .unwrap();
        let bore = ParamRef::User(id);
        let locked = crate::params::limits::ParamLimits {
            locked: true,
            ..Default::default()
        };
        doc.set_param_limits(id, locked).unwrap();
        assert!(doc.set_param_value(&bore, 13.0).is_err());
        assert!(doc.set_formula(&bore, "20mm").is_err());
        doc.set_param_limits(id, Default::default()).unwrap();
        doc.set_param_value(&bore, 13.0).unwrap();
    }
}
