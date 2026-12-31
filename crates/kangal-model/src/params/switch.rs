// SPDX-License-Identifier: AGPL-3.0-or-later
//! `Active`, the value of a feature that says whether it is there
//! (docs/design/values.md): a formula, a rule or a column of a table can set
//! it. No is the same as Deactivate by hand.

use super::{ParamKind, ParamRef, ParamRow};
use crate::doc::{Document, Feature, FeatureId};

/// The path of the value below its feature.
pub const ACTIVE: &str = "Active";

impl Document {
    /// The value `Active` of feature `id`, when it can be switched.
    pub fn switch_of(&self, id: FeatureId) -> Option<ParamRef> {
        self.can_deactivate(id)
            .then(|| ParamRef::feature(id, ACTIVE))
    }

    /// Is `r` the value `Active` of a feature (and no number of that name)?
    pub fn is_switch(&self, r: &ParamRef) -> bool {
        let own = matches!(r, ParamRef::Feature { path, .. } if path == ACTIVE);
        own && self.param_value(r).is_some_and(|v| v.1 == ParamKind::Truth)
    }

    /// 1 when `f` is active, 0 when not, for the path of [`ACTIVE`].
    pub(super) fn switch_value(&self, f: &Feature, path: &str) -> Option<f64> {
        let own = path == ACTIVE && self.can_deactivate(f.id);
        own.then(|| f64::from(u8::from(!f.deactivated)))
    }

    /// The `Active` values of all features that can be switched, with what
    /// sets them.
    pub fn switch_rows(&self) -> Vec<ParamRow> {
        let ids = self.state.features.iter().map(|f| f.id);
        ids.filter_map(|id| self.switch_row(id)).collect()
    }

    /// The parameters for a list with this filter on their names: whether each
    /// feature is there is among them once something is asked for.
    pub fn param_rows_for(&self, filter: &str) -> Vec<ParamRow> {
        let mut rows = self.param_rows();
        if filter.trim().is_empty() {
            return rows;
        }
        for row in self.switch_rows() {
            if rows.iter().all(|r| r.target != row.target) {
                rows.push(row);
            }
        }
        rows
    }

    pub(super) fn switch_row(&self, id: FeatureId) -> Option<ParamRow> {
        let target = self.switch_of(id)?;
        Some(ParamRow {
            name: self.param_label(&target),
            kind: ParamKind::Truth,
            value: self.param_value(&target)?.0,
            text: String::new(),
            relation: self.relation_shown(&target),
            user: false,
            known: true,
            target,
        })
    }

    /// What sets whether one of `ids` is there, by name: such a feature
    /// cannot be switched by hand.
    pub fn switched_by(&self, ids: &[FeatureId]) -> Option<(FeatureId, String)> {
        ids.iter().find_map(|&id| {
            let by = self.driver_of(&self.switch_of(id)?)?;
            Some((id, by.name))
        })
    }
}
