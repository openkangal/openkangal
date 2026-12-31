// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which of the supports of a response case move, as a list of its dialog
//! (docs/design/response-cases.md, "One support alone").

use crate::analysis::{ItemId, Study, StudyKind};
use crate::command::{Field, FieldValue};
use crate::i18n::{tr, Lang};

/// The list.
pub(in crate::commands) const MOVES: &str = "f_ana_support_moves";

/// The supports of the study in the dialog.
#[derive(Default)]
pub(in crate::commands) struct Movers {
    supports: Vec<(ItemId, String)>,
    /// What stands for all of them.
    all: String,
}

impl Movers {
    pub(in crate::commands) fn of(study: &Study, lang: Lang) -> Movers {
        // What holds from a point cannot move alone yet.
        let own = study.restraints.iter().filter(|r| !r.what.is_of_point());
        Movers {
            supports: own.map(|r| (r.id, r.name.clone())).collect(),
            all: tr(lang, "ana_all_supports").to_owned(),
        }
    }

    /// The list, where one support can move and another one stand still.
    pub(in crate::commands) fn push_row(&self, kind: StudyKind, out: &mut Vec<Field>) {
        let Some(own) = kind.shaking().filter(|_| kind.can_move_one()) else {
            return;
        };
        if self.supports.len() < 2 && own.only.is_none() {
            return;
        }
        let at = |id| self.supports.iter().position(|s| Some(s.0) == id);
        // One that is gone is no row: nothing is chosen then.
        let selected = match own.only {
            None => Some(0),
            only => at(only).map(|i| i + 1),
        };
        out.push(Field {
            key: MOVES,
            value: FieldValue::List {
                rows: self.supports.len() + 1,
                selected,
            },
        });
    }

    pub(in crate::commands) fn names(&self) -> impl Iterator<Item = String> + '_ {
        let names = self.supports.iter().map(|s| s.1.clone());
        std::iter::once(self.all.clone()).chain(names)
    }

    /// Row `row` was clicked.
    pub(in crate::commands) fn select(&self, kind: &mut StudyKind, row: Option<usize>) {
        if let Some(own) = kind.shaking_mut() {
            let chosen = row.and_then(|r| self.supports.get(r.checked_sub(1)?));
            own.only = chosen.map(|s| s.0);
        }
    }
}
