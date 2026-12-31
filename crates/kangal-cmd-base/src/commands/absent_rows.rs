// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of a check or a sum over a product that name what it could not
//! look at (docs/design/assembly.md, "What is not here"): one list, the same
//! in every window, from `Cx::constraints.absent`.

use crate::absent::{self, Absent, Missed};
use crate::command::{Cx, Field, FieldValue, ListRow, Pick};
use crate::doc::FeatureId;
use crate::i18n::Lang;
use crate::product::{view_id, ComponentId};

/// The key of the list.
pub const ABSENT: &str = "f_absent";

/// What was not here when the answer was made.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AbsentRows(Vec<(Option<ComponentId>, Missed)>);

impl AbsentRows {
    /// What is not here of `items` (view ids of components); none given: of
    /// the whole product.
    pub fn of(cx: &Cx, items: &[FeatureId]) -> AbsentRows {
        AbsentRows::which(cx, items, |_| true)
    }

    /// Those of them `keep` says yes for.
    pub fn which(cx: &Cx, items: &[FeatureId], keep: impl Fn(&Absent) -> bool) -> AbsentRows {
        let Some(p) = cx.doc.product() else {
            return AbsentRows::default();
        };
        let found = absent::of(p, &cx.constraints.absent, items).into_iter();
        let row = |a: Absent| (Some(a.component), a.missed(Lang::En));
        AbsentRows(found.filter(|a| keep(a)).map(row).collect())
    }

    /// Those named with an answer kept earlier.
    pub fn kept(list: &[Missed]) -> AbsentRows {
        AbsentRows(list.iter().map(|m| (None, m.clone())).collect())
    }

    /// Was everything here?
    pub fn is_whole(&self) -> bool {
        self.0.is_empty()
    }

    /// Each with why, to keep or to write.
    pub fn list(&self) -> Vec<Missed> {
        self.0.iter().map(|(_, m)| m.clone()).collect()
    }

    /// The list, when something was not here.
    pub fn field(&self) -> Option<Field> {
        (!self.is_whole()).then_some(Field {
            key: ABSENT,
            value: FieldValue::List {
                rows: self.0.len(),
                selected: None,
            },
        })
    }

    pub fn rows(&self) -> Vec<ListRow> {
        let pick = |c: ComponentId| Pick::Feature(view_id(c, 0));
        let row = |(c, m): &(Option<ComponentId>, Missed)| ListRow {
            key: "",
            items: c.map(pick).into_iter().collect(),
            text: Some(m.to_string()),
        };
        self.0.iter().map(row).collect()
    }

    /// For the status bar, when a file was written without them.
    pub fn note(&self) -> Option<(&'static str, String)> {
        (!self.is_whole()).then(|| ("note_absent", absent::line(&self.list())))
    }
}
