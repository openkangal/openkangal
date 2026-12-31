// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of a restraint or load that can take its values from a
//! calculated bearing (docs/design/bearings.md, "Into other studies"): the
//! list of the cases that give them, and of a heat how much of it goes in.
//! They are left out while there is no such case.

use super::analysis_cases::text_row;
use super::analysis_values::What;
use super::bearing_values::DAMPING;
use crate::analysis::{
    given_to_load, given_to_restraint, Analysis, Input, ItemId, Study, BEARING_HEAT,
};
use crate::command::{Field, FieldValue, ListRow};
use crate::i18n::{tr, Lang};

const FROM: &str = "f_ana_feed_bearing";
const SHARE: &str = "f_ana_given_share";

/// Where the values of what a dialog makes come from.
#[derive(Default)]
pub(crate) struct GivenBy {
    /// What it can take, when the study can.
    what: Option<&'static str>,
    from: Vec<(ItemId, String)>,
    /// The study it takes it from, and how many times.
    chosen: Option<(ItemId, f64)>,
}

impl GivenBy {
    /// As `input` has it.
    pub(crate) fn load(&mut self, input: Option<&Input>) {
        self.chosen = input.map(|i| (i.from, i.factor));
    }

    /// Takes over what `made` can take in `study` now.
    pub(crate) fn follow(&mut self, a: &Analysis, study: Option<&Study>, made: What) {
        let takes = match made {
            What::Restraint(r) => given_to_restraint(&r),
            What::Load(l) => given_to_load(&l),
            What::Size(_) => None,
        };
        let fed = |s: &&Study| {
            let mut feeds = s.kind.about().feeds.iter();
            feeds.any(|f| Some(f.what) == takes)
        };
        let study = study.filter(fed);
        self.what = takes.filter(|_| study.is_some());
        self.from = match (self.what, study) {
            (Some(what), Some(s)) => (a.givers(what, s.id).into_iter())
                .map(|g| (g.id, g.name.clone()))
                .collect(),
            _ => Vec::new(),
        };
        let there = |c: &(ItemId, f64)| self.from.iter().any(|f| f.0 == c.0);
        self.chosen = self.chosen.filter(there);
    }

    /// For [`Study::give`].
    pub(crate) fn given(&self) -> Option<(ItemId, &'static str, f64)> {
        let (from, share) = self.chosen?;
        Some((from, self.what?, share))
    }

    /// Does row `key` not count, because its value is calculated?
    pub(crate) fn hides(&self, key: &str) -> bool {
        // The damping typed is added to that of the bearing.
        self.given().is_some() && key != DAMPING
    }

    pub(crate) fn push_rows(&self, out: &mut Vec<Field>) {
        if self.from.is_empty() {
            return;
        }
        let at = |c: (ItemId, f64)| self.from.iter().position(|f| f.0 == c.0);
        out.push(Field {
            key: FROM,
            value: FieldValue::List {
                rows: self.from.len() + 1,
                selected: Some(self.chosen.and_then(at).map_or(0, |i| i + 1)),
            },
        });
        if let Some((_, BEARING_HEAT, share)) = self.given() {
            out.push(Field {
                key: SHARE,
                value: FieldValue::Number(share),
            });
        }
    }

    /// The rows of list `key`; `None`: it is not this one.
    pub(crate) fn list(&self, key: &str, lang: Lang) -> Option<Vec<ListRow>> {
        let names = self.from.iter().map(|f| f.1.clone());
        let all = std::iter::once(tr(lang, "ana_given_typed").to_owned()).chain(names);
        (key == FROM).then(|| all.map(text_row).collect())
    }

    /// False when `key` is not its list.
    pub(crate) fn select(&mut self, key: &str, row: Option<usize>) -> bool {
        if key != FROM {
            return false;
        }
        let from = row.and_then(|r| r.checked_sub(1));
        let from = from.and_then(|r| self.from.get(r)).map(|f| f.0);
        let share = self.chosen.map_or(1.0, |c| c.1);
        self.chosen = from.map(|id| (id, share));
        true
    }

    /// False when `key` is no row of it.
    pub(crate) fn set(&mut self, key: &str, value: &FieldValue) -> bool {
        if let (SHARE, FieldValue::Number(v), Some(own)) = (key, value, &mut self.chosen) {
            if v.is_finite() && *v >= 0.0 {
                own.1 = *v;
            }
        }
        key == SHARE
    }
}
