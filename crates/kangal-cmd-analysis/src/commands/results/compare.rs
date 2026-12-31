// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of Results that hold a picture against another study: beside it
//! in the same colours, or the difference of the values.

use super::super::analysis_cases::text_row;
use crate::analysis::{Against, AgainstHow, ItemId, Picture};
use crate::analysis_source::Sources;
use crate::command::{Cx, Field, FieldValue, ListRow};
use crate::i18n::tr;
use crate::picture::Solved;

pub(super) const WITH: &str = "f_ana_compare";
const HOW: &str = "f_ana_compare_as";
const MODE: &str = "f_ana_compare_mode";
const AS: &[&str] = &["ana_beside", "ana_difference"];

/// The studies the shown one can be held against.
#[derive(Clone, Debug, Default)]
pub(super) struct Others {
    list: Vec<(ItemId, String)>,
    nothing: String,
    /// How many steps the chosen one has.
    steps: usize,
}

impl Others {
    /// The solved studies with the same kind of values as `study`.
    pub(super) fn of(cx: &Cx, study: ItemId, picture: &Picture) -> Others {
        let Some(a) = cx.doc.analysis() else {
            return Others::default();
        };
        let sources: &Sources = &cx.analysis;
        let shows = a.study(study).map(|s| s.kind.about().shows);
        let all = a.studies.iter();
        let fits = all.filter(|s| s.id != study && Some(s.kind.about().shows) == shows);
        let solved = fits.filter_map(|s| Some((s, Solved::of(a, s, sources)?)));
        let chosen = picture.against.map(|a| a.study);
        let mut out = Others {
            nothing: tr(cx.options.language, "ana_compare_none").to_owned(),
            ..Others::default()
        };
        for (s, solved) in solved {
            if Some(s.id) == chosen {
                out.steps = solved.fields.steps.len();
            }
            out.list.push((s.id, s.name.clone()));
        }
        out
    }

    pub(super) fn push_rows(&self, picture: &Picture, out: &mut Vec<Field>) {
        if self.list.is_empty() {
            return;
        }
        let chosen = picture.against.map(|a| a.study);
        let at = chosen.and_then(|id| self.list.iter().position(|o| o.0 == id));
        let mut push = |key, value| out.push(Field { key, value });
        push(
            WITH,
            FieldValue::List {
                rows: self.list.len() + 1,
                selected: Some(at.map_or(0, |i| i + 1)),
            },
        );
        let Some(against) = picture.against else {
            return;
        };
        let selected = usize::from(against.how == AgainstHow::Difference);
        push(
            HOW,
            FieldValue::Choice {
                options: AS,
                selected,
            },
        );
        if self.steps > 1 {
            push(
                MODE,
                FieldValue::Integer {
                    value: against.step as i64 + 1,
                    min: 1,
                    max: self.steps as i64,
                },
            );
        }
    }

    pub(super) fn rows(&self) -> Vec<ListRow> {
        let names = self.list.iter().map(|o| o.1.clone());
        let all = std::iter::once(self.nothing.clone()).chain(names);
        all.map(text_row).collect()
    }

    /// Row `row` of the list was chosen.
    pub(super) fn choose(&self, picture: &mut Picture, row: usize) {
        let study = row.checked_sub(1).and_then(|i| self.list.get(i));
        let how = picture.against.map_or(AgainstHow::Beside, |a| a.how);
        picture.against = study.map(|s| Against {
            study: s.0,
            step: picture.step,
            how,
        });
    }

    /// False when `key` is no row of these.
    pub(super) fn set(&self, picture: &mut Picture, key: &str, value: FieldValue) -> bool {
        let Some(against) = &mut picture.against else {
            return false;
        };
        match (key, value) {
            (HOW, FieldValue::Choice { selected, .. }) => {
                against.how = match selected {
                    1 => AgainstHow::Difference,
                    _ => AgainstHow::Beside,
                };
            }
            (MODE, FieldValue::Integer { value, .. }) => {
                against.step = value.clamp(1, self.steps.max(1) as i64) as usize - 1;
            }
            _ => return false,
        }
        true
    }
}
