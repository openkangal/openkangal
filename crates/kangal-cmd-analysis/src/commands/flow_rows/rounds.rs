// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of how the rounds of a flow go: how many, what they begin from, when they may
//! end, and how short their steps are.

use super::{choice, row};
use crate::analysis::{FlowBegins, FlowEnds, Flowing};
use crate::command::{Field, FieldValue};
use crate::i18n::{tr, Lang};

const ROUNDS: &str = "f_ana_flow_rounds";
const BEGINS: &str = "f_ana_flow_begins";
const ENDS: &str = "f_ana_flow_ends_when";
const SHORT: &str = "f_ana_flow_short_steps";

pub(super) fn rows(own: &Flowing, out: &mut Vec<Field>) {
    let [min, max] = Flowing::ROUNDS.map(i64::from);
    let value = own.rounds.into();
    out.push(row(ROUNDS, FieldValue::Integer { value, min, max }));
    // Over time from rest there is no steady flow to begin or to end.
    if own.time.is_some_and(|t| t.from_rest) {
        return;
    }
    out.push(choice(ENDS, FlowEnds::KEYS, &FlowEnds::ALL, own.ends));
    out.push(choice(
        BEGINS,
        FlowBegins::KEYS,
        &FlowBegins::ALL,
        own.begins,
    ));
    out.push(row(SHORT, FieldValue::Bool(own.short_steps)));
}

/// Takes `value` of row `key`, when it is one of these.
pub(super) fn set(own: &mut Flowing, key: &str, value: FieldValue) {
    match (key, value) {
        (ROUNDS, FieldValue::Integer { value, .. }) => {
            let [least, most] = Flowing::ROUNDS.map(i64::from);
            own.rounds = value.clamp(least, most) as u32;
        }
        (ENDS, FieldValue::Choice { selected, .. }) => {
            own.ends = FlowEnds::ALL.get(selected).copied().unwrap_or(own.ends);
        }
        (BEGINS, FieldValue::Choice { selected, .. }) => {
            own.begins = FlowBegins::ALL.get(selected).copied().unwrap_or(own.begins);
        }
        (SHORT, FieldValue::Bool(on)) => own.short_steps = on,
        _ => {}
    }
}

/// What is not as usual, for the report.
pub(super) fn said(own: &Flowing, lang: Lang, out: &mut Vec<(&'static str, String)>) {
    let word = |key: &str| tr(lang, key).to_owned();
    if own.ends != FlowEnds::Stands {
        out.push((ENDS, word(FlowEnds::KEYS[own.ends as usize])));
    }
    if own.begins != FlowBegins::Rest {
        out.push((BEGINS, word(FlowBegins::KEYS[own.begins as usize])));
    }
    if own.short_steps {
        out.push((SHORT, word("ana_yes")));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::FlowOverTime;

    #[test]
    fn a_flow_from_rest_over_time_has_no_steady_rounds() {
        let count = |own: &Flowing| {
            let mut out = Vec::new();
            rows(own, &mut out);
            out.len()
        };
        let mut own = Flowing::USUAL;
        assert_eq!(count(&own), 4);
        own.time = Some(FlowOverTime {
            from_rest: true,
            ..FlowOverTime::USUAL
        });
        assert_eq!(count(&own), 1);
        let mut said_now = Vec::new();
        said(&own, Lang::En, &mut said_now);
        assert!(said_now.is_empty(), "nothing unusual: {said_now:?}");
    }
}
