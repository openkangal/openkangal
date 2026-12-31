// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of a stiffener of a moulded part: lean, rounds, and what comes
//! of them (docs/design/stiffener.md §8).

use crate::command::{Field, FieldValue};
use crate::doc::{HeldAt, RibMould, StiffenerMode};
use crate::i18n::{tr, Lang};
use crate::stiffener::mould::Reading;
use crate::units::{NumberFormat, Quantity as Q};

const LEAN: &str = "f_stiffener_lean";
const HELD: &str = "f_stiffener_held";
const FOOT: &str = "f_stiffener_foot";
const AROUND: &str = "f_stiffener_around";
const TOP: &str = "f_stiffener_top";
pub const TOLD: &str = "f_stiffener_told";
/// In `HeldAt::ALL` order.
const HELDS: &[&str] = &["stiffener_held_top", "stiffener_held_foot"];

pub fn rows(m: &RibMould, mode: StiffenerMode, told: bool) -> Vec<Field> {
    let row = |key, value| Field { key, value };
    let from_top = mode == StiffenerMode::FromTop;
    let mut out = Vec::new();
    if from_top {
        out.push(row(LEAN, FieldValue::Angle(m.lean)));
        if m.lean != 0.0 {
            let selected = HeldAt::ALL.iter().position(|h| *h == m.held);
            out.push(row(
                HELD,
                FieldValue::Choice {
                    options: HELDS,
                    selected: selected.unwrap_or(0),
                },
            ));
        }
    }
    out.push(row(FOOT, FieldValue::Length(m.foot)));
    if from_top && m.foot != 0.0 {
        out.push(row(AROUND, FieldValue::Bool(m.around)));
    }
    out.push(row(TOP, FieldValue::Length(m.top)));
    if told {
        out.push(row(TOLD, FieldValue::Text));
    }
    out
}

/// Was the row one of these?
pub fn set(m: &mut RibMould, key: &str, value: &FieldValue) -> bool {
    match (key, value) {
        (LEAN, FieldValue::Angle(v)) => m.lean = *v,
        (HELD, FieldValue::Choice { selected, .. }) => {
            m.held = HeldAt::ALL.get(*selected).copied().unwrap_or_default();
        }
        (FOOT, FieldValue::Length(v)) => m.foot = *v,
        (AROUND, FieldValue::Bool(on)) => m.around = *on,
        (TOP, FieldValue::Length(v)) => m.top = *v,
        _ => return false,
    }
    true
}

/// The rib in numbers, and how much thicker the part gets under it.
pub fn told(r: &Reading, f: &NumberFormat, lang: Lang) -> String {
    let say = |key, values: &[String]| {
        (values.iter()).fold(tr(lang, key).to_owned(), |t, v| t.replacen("{}", v, 1))
    };
    let long = |v| f.text(Q::Length, v);
    let mut out = say(
        "stiffener_told",
        &[long(r.height), long(r.top), long(r.foot)],
    );
    if let Some(ball) = r.heap {
        out.push_str(". ");
        let share = format!("{:.0}", 100.0 * ball / r.floor);
        out.push_str(&say("stiffener_heap", &[share, long(r.floor)]));
    }
    out
}
