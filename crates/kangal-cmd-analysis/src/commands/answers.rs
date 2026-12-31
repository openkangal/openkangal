// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of a study's dialog for a result that comes back into it
//! (docs/design/study-loops.md, "In the window"): from which of the studies
//! made with it, and when the two agree. No rows while there is none.

use super::analysis_cases::text_row;
use crate::analysis::{Analysis, Back, BackWay, ItemId, Study};
use crate::command::{Field, FieldValue, ListRow};

const FROM: &str = "f_ana_back";
const LIMIT: &str = "f_ana_back_limit";
const MOST: &str = "f_ana_back_most";
const WAY: &str = "f_ana_back_way";
const PART: &str = "f_ana_back_part";
const GOES_ON: &str = "f_ana_back_goes_on";

/// Of the study a dialog changes.
#[derive(Default)]
pub(super) struct Answers {
    /// The studies something can come back from, with what.
    from: Vec<(ItemId, String, &'static str)>,
    back: Option<Back>,
}

impl Answers {
    pub fn of(a: &Analysis, study: &Study) -> Answers {
        let of = |s: &Study| {
            let led = a.leads_back(s.id, study.id).into_iter().next()?;
            Some((s.id, s.name.clone(), led.what))
        };
        Answers {
            from: a.studies.iter().filter_map(of).collect(),
            back: study.back.first().cloned(),
        }
    }

    /// What comes back from now on.
    pub fn back(&self) -> Option<Back> {
        self.back.clone()
    }

    pub fn push_rows(&self, out: &mut Vec<Field>) {
        if self.from.is_empty() {
            return;
        }
        let mut row = |key, value| out.push(Field { key, value });
        let id = self.back.as_ref().map(|b| b.from);
        let at = self.from.iter().position(|f| Some(f.0) == id);
        row(
            FROM,
            FieldValue::List {
                rows: self.from.len() + 1,
                selected: Some(at.map_or(0, |i| i + 1)),
            },
        );
        let Some(back) = &self.back else { return };
        row(LIMIT, FieldValue::Number(100.0 * back.limit));
        let [min, max] = Back::ROUNDS.map(i64::from);
        let value = i64::from(back.most);
        row(MOST, FieldValue::Integer { value, min, max });
        row(
            WAY,
            FieldValue::Choice {
                options: BackWay::KEYS,
                selected: back.way.index(),
            },
        );
        if !matches!(back.way, BackWay::Found | BackWay::AsItIs) {
            row(PART, FieldValue::Number(back.part));
        }
        row(GOES_ON, FieldValue::Bool(back.goes_on));
    }

    /// The rows of list `key`; `nothing` is the first one. `None`: it is not
    /// this one.
    pub fn list(&self, key: &str, nothing: &str) -> Option<Vec<ListRow>> {
        let names = self.from.iter().map(|f| f.1.clone());
        let all = std::iter::once(nothing.to_owned()).chain(names);
        (key == FROM).then(|| all.map(text_row).collect())
    }

    /// False when `key` is not the list of these.
    pub fn select(&mut self, key: &str, row: Option<usize>) -> bool {
        if key != FROM {
            return false;
        }
        let from = row.and_then(|r| r.checked_sub(1));
        let from = from.and_then(|r| self.from.get(r));
        self.back = from.map(|(id, _, what)| match &self.back {
            Some(old) => Back {
                from: *id,
                what: (*what).to_owned(),
                ..old.clone()
            },
            None => Back::new(*id, what),
        });
        true
    }

    pub fn set(&mut self, key: &str, value: &FieldValue) {
        let Some(back) = &mut self.back else { return };
        let mut next = back.clone();
        match (key, value) {
            (LIMIT, FieldValue::Number(v)) => next.limit = v / 100.0,
            (MOST, FieldValue::Integer { value, .. }) => {
                next.most = u32::try_from(*value).unwrap_or(0);
            }
            (WAY, FieldValue::Choice { selected, .. }) => {
                next.way = BackWay::ALL.get(*selected).copied().unwrap_or_default();
            }
            (PART, FieldValue::Number(v)) => next.part = *v,
            (GOES_ON, FieldValue::Bool(on)) => next.goes_on = *on,
            _ => return,
        }
        if next.is_usable() {
            *back = next;
        }
    }
}
