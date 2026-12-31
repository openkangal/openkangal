// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a turning body let go, as rows of the dialog of an Impact study and
//! as lines of the report (docs/design/impact-cases.md, "Let go from a
//! turning body").

use super::blow::WAYS;
use super::pieces;
use crate::analysis::{StudyKind, Thrown, Toward};
use crate::command::{Field, FieldValue};
use crate::i18n::{tr, Lang};
use crate::units::{NumberFormat, Quantity};

pub(super) const THROWN: &str = "f_ana_thrown";
const TURNS: &str = "f_ana_thrown_turns";
const ABOUT: &str = "f_ana_thrown_about";
const ALONG: [&str; 3] = [
    "f_ana_thrown_along_x",
    "f_ana_thrown_along_y",
    "f_ana_thrown_along_z",
];
const THROUGH: [&str; 3] = ["f_ana_thrown_x", "f_ana_thrown_y", "f_ana_thrown_z"];

/// Does `kind` take its speed from a turning body?
pub(super) fn is(kind: StudyKind) -> bool {
    matches!(kind, StudyKind::Impact(h) if h.thrown.is_some())
}

/// Is `key` a row of the axis?
pub(super) fn is_of_axis(key: &str) -> bool {
    key == ABOUT || ALONG.contains(&key) || THROUGH.contains(&key)
}

/// What the number of row `key` measures.
pub(super) fn quantity_of(key: &str) -> Option<Quantity> {
    (key == TURNS).then_some(Quantity::AngularVelocity)
}

pub(super) fn push_rows(thrown: Option<Thrown>, out: &mut Vec<Field>) {
    let mut push = |key, value| out.push(Field { key, value });
    push(THROWN, FieldValue::Bool(thrown.is_some()));
    let Some(t) = thrown else { return };
    push(TURNS, FieldValue::Number(t.turns));
    let options = WAYS;
    let selected = match t.along {
        Some(_) => WAYS.len() - 1,
        None => t.about.index(),
    };
    push(ABOUT, FieldValue::Choice { options, selected });
    for (key, v) in ALONG.into_iter().zip(t.along.into_iter().flatten()) {
        push(key, FieldValue::Number(v));
    }
    for (key, v) in THROUGH.into_iter().zip(t.through) {
        push(key, FieldValue::Length(v));
    }
}

/// Puts `value` of row `key` into `thrown`; was it one of these rows?
pub(super) fn set(thrown: &mut Option<Thrown>, key: &str, value: FieldValue) -> bool {
    if let (THROWN, FieldValue::Bool(on)) = (key, value) {
        *thrown = on.then_some(Thrown::USUAL);
        return true;
    }
    let Some(own) = thrown else { return false };
    match (key, value) {
        (TURNS, FieldValue::Number(v)) if v != 0.0 && v.is_finite() => own.turns = v,
        (ABOUT, FieldValue::Choice { selected, .. }) => {
            // The typed way starts as the axis it was.
            let now = own.direction();
            let axis = Toward::ALL.get(selected).copied();
            own.about = axis.unwrap_or(own.about);
            own.along = axis.is_none().then_some(now);
        }
        (key, FieldValue::Number(v)) if v.is_finite() && ALONG.contains(&key) => {
            let part = ALONG.iter().zip(own.along.iter_mut().flatten());
            part.filter(|(k, _)| **k == key)
                .for_each(|(_, own)| *own = v);
        }
        (key, FieldValue::Length(v)) if v.is_finite() => {
            let Some(i) = THROUGH.iter().position(|k| *k == key) else {
                return false;
            };
            own.through[i] = v;
        }
        _ => return false,
    }
    true
}

/// The settings in words: the text key of each, and its value.
pub(super) fn said(t: Thrown, f: &NumberFormat, lang: Lang) -> Vec<(&'static str, String)> {
    let mut out = vec![
        (TURNS, f.result(Quantity::AngularVelocity, t.turns)),
        (
            ABOUT,
            match t.along {
                Some(d) => d.map(|v| f.result_number(Quantity::Real, v)).join(", "),
                None => tr(lang, Toward::KEYS[t.about.index()]).to_owned(),
            },
        ),
    ];
    let through = THROUGH.into_iter().zip(t.through);
    out.extend(through.map(|(key, v)| (key, f.result(Quantity::Length, v))));
    out.extend(t.piece.into_iter().flat_map(|p| pieces::said(p, f, lang)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rows_come_with_the_switch_and_take_what_they_show() {
        let mut own = None;
        assert!(!set(&mut own, TURNS, FieldValue::Number(500.0)));
        assert!(set(&mut own, THROWN, FieldValue::Bool(true)));
        assert!(set(&mut own, TURNS, FieldValue::Number(500.0)));
        assert!(set(&mut own, THROUGH[1], FieldValue::Length(12.0)));
        let t = own.unwrap();
        assert_eq!((t.turns, t.through), (500.0, [0.0, 12.0, 0.0]));
        let mut rows = Vec::new();
        push_rows(own, &mut rows);
        assert_eq!(rows.len(), 6);
        let options = WAYS;
        let selected = WAYS.len() - 1;
        assert!(set(
            &mut own,
            ABOUT,
            FieldValue::Choice { options, selected }
        ));
        assert!(set(&mut own, ALONG[0], FieldValue::Number(2.0)));
        assert_eq!(own.unwrap().along, Some([2.0, 0.0, 1.0]));
        // Standing still nothing is let go.
        assert!(!set(&mut own, TURNS, FieldValue::Number(0.0)));
        assert!(set(&mut own, THROWN, FieldValue::Bool(false)) && own.is_none());
    }
}
