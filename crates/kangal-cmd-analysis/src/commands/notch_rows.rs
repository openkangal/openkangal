// SPDX-License-Identifier: AGPL-3.0-or-later
//! How a fatigue case counts notches, the events of its loads and the small
//! turns of a history, as rows of its dialog and as lines of the report
//! (docs/design/study-kinds.md, "Fatigue").

use crate::analysis::{EventsMeet, NotchRule, Repeating, Repeats};
use crate::command::{Field, FieldValue};
use crate::i18n::{tr, Lang};
use crate::units::{NumberFormat, Quantity};

const NOTCH: &str = "f_ana_notch";
pub(super) const LENGTH: &str = "f_ana_notch_length";
const MEET: &str = "f_ana_events_meet";
/// Percent.
const CLEAN: &str = "f_ana_history_clean";

/// What belongs to the way the loads come.
pub(super) fn push_loading(r: Repeating, out: &mut Vec<Field>) {
    if r.comes == Repeats::Events {
        let (options, selected) = (EventsMeet::KEYS, r.meet.index());
        out.push(Field {
            key: MEET,
            value: FieldValue::Choice { options, selected },
        });
    }
    if r.comes == Repeats::History {
        out.push(Field {
            key: CLEAN,
            value: FieldValue::Number(100.0 * r.clean),
        });
    }
}

pub(super) fn push_notch(r: Repeating, out: &mut Vec<Field>) {
    // Local strains bring a rule of their own.
    if r.by_strain {
        return;
    }
    let (options, selected) = (NotchRule::KEYS, r.notch.index());
    out.push(Field {
        key: NOTCH,
        value: FieldValue::Choice { options, selected },
    });
    out.extend(r.notch.length().map(|mm| Field {
        key: LENGTH,
        value: FieldValue::Number(mm),
    }));
}

/// False when `key` is none of these.
pub(super) fn set(r: &mut Repeating, key: &str, value: FieldValue) -> bool {
    match (key, value) {
        (NOTCH, FieldValue::Choice { selected, .. }) => {
            let mm = r.notch.length().unwrap_or(0.0);
            r.notch = NotchRule::of_index(selected, mm);
        }
        (LENGTH, FieldValue::Number(mm)) if (0.0..=NotchRule::LONGEST).contains(&mm) => {
            r.notch = NotchRule::of_index(r.notch.index(), mm);
        }
        (MEET, FieldValue::Choice { selected, .. }) => {
            let chosen = EventsMeet::ALL.get(selected);
            r.meet = chosen.copied().unwrap_or(r.meet);
        }
        (CLEAN, FieldValue::Number(v)) if (0.0..=100.0 * Repeating::LARGEST_CLEAN).contains(&v) => {
            r.clean = v / 100.0;
        }
        (NOTCH | LENGTH | MEET | CLEAN, _) => {}
        _ => return false,
    }
    true
}

pub(super) fn said(r: Repeating, f: &NumberFormat, lang: Lang) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    if r.comes == Repeats::Events {
        out.push((MEET, tr(lang, EventsMeet::KEYS[r.meet.index()]).to_owned()));
    }
    if r.clean > 0.0 {
        out.push((CLEAN, f.result_number(Quantity::Real, 100.0 * r.clean)));
    }
    // The usual peak is not said.
    if let Some(mm) = r.notch.length() {
        out.push((NOTCH, tr(lang, NotchRule::KEYS[r.notch.index()]).to_owned()));
        if mm > 0.0 {
            out.push((LENGTH, f.result(Quantity::Length, mm)));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pick(r: &mut Repeating, key: &str, selected: usize) {
        let options: &'static [&'static str] = &[];
        assert!(set(r, key, FieldValue::Choice { options, selected }));
        *r = r.fitting();
    }

    fn keys(r: Repeating) -> Vec<&'static str> {
        let mut rows = Vec::new();
        push_loading(r, &mut rows);
        push_notch(r, &mut rows);
        rows.into_iter().map(|f| f.key).collect()
    }

    #[test]
    fn rows_come_with_the_loads_they_belong_to() {
        let mut r = Repeating::USUAL;
        assert_eq!(keys(r), [NOTCH]);
        r.comes = Repeats::Events;
        pick(&mut r, MEET, 2);
        assert_eq!((r.meet, keys(r)), (EventsMeet::InOrder, vec![MEET, NOTCH]));
        r.comes = Repeats::History;
        r = r.fitting();
        assert!(set(&mut r, CLEAN, FieldValue::Number(5.0)));
        assert!(set(&mut r, CLEAN, FieldValue::Number(80.0)));
        assert_eq!((r.meet, r.clean), (EventsMeet::Worst, 0.05));
        r.comes = Repeats::Reversed;
        assert_eq!(r.fitting().clean, 0.0);
    }

    /// The fall of a bending stress is in the rule already, and local strains
    /// have a rule of their own.
    #[test]
    fn a_rule_for_notches_takes_the_place_of_the_size() {
        let mut r = Repeating::USUAL;
        r.made.size = Some(40.0);
        pick(&mut r, NOTCH, 1);
        assert_eq!((r.notch, r.made.size), (NotchRule::Line(0.0), None));
        assert!(set(&mut r, LENGTH, FieldValue::Number(0.2)));
        pick(&mut r, NOTCH, 2);
        assert_eq!(r.notch, NotchRule::Point(0.2));
        assert_eq!(keys(r), [NOTCH, LENGTH]);
        r.by_strain = true;
        r = r.fitting();
        assert_eq!((r.notch, keys(r)), (NotchRule::Peak, vec![]));
    }
}
