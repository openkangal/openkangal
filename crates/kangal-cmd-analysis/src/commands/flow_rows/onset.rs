// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of where the layers on bodies in a stream turn turbulent
//! (docs/design/flow-onset.md).

use super::{number, row};
use crate::analysis::{FlowOnset, FlowStir, Flowing};
use crate::command::{Field, FieldValue};
use crate::i18n::{tr, Lang};
use crate::units::{NumberFormat, Quantity};

const ONSET: &str = "f_ana_flow_onset";
const BEHIND: &str = "f_ana_flow_onset_behind";
const STIR: &str = "f_ana_flow_stir";
const RATIO: &str = "f_ana_flow_stir_ratio";

pub(super) fn rows(own: &Flowing, out: &mut Vec<Field>) {
    if !own.takes_onset() {
        return;
    }
    let onset = own.eddies.onset;
    out.push(row(
        ONSET,
        FieldValue::Choice {
            options: FlowOnset::KEYS,
            selected: onset.index(),
        },
    ));
    match onset {
        FlowOnset::AtOnce => {}
        FlowOnset::Behind(at) => out.push(row(BEHIND, FieldValue::Length(at))),
        FlowOnset::Found(s) | FlowOnset::FoundInPlace(s) => {
            out.extend([number(STIR, s.percent), number(RATIO, s.ratio)]);
        }
    }
}

/// Takes `value` of row `key`, when it is one of these.
pub(super) fn set(own: &mut Flowing, key: &str, value: FieldValue) {
    let onset = &mut own.eddies.onset;
    match (key, value, onset) {
        (ONSET, FieldValue::Choice { selected, .. }, onset) => {
            // Its numbers stay while the kind does.
            if selected != onset.index() {
                *onset = FlowOnset::of_index(selected);
            }
        }
        (BEHIND, FieldValue::Length(v), FlowOnset::Behind(at)) if v >= 0.0 && v.is_finite() => {
            *at = v;
        }
        (key, FieldValue::Number(v), FlowOnset::Found(s) | FlowOnset::FoundInPlace(s))
            if v > 0.0 && v.is_finite() =>
        {
            match key {
                STIR => s.percent = v.min(FlowStir::MOST),
                RATIO => s.ratio = v,
                _ => {}
            }
        }
        _ => {}
    }
}

/// What is not as usual, for the report.
pub(super) fn said(
    own: &Flowing,
    f: &NumberFormat,
    lang: Lang,
    out: &mut Vec<(&'static str, String)>,
) {
    if !own.takes_onset() || own.eddies.onset == FlowOnset::AtOnce {
        return;
    }
    let onset = own.eddies.onset;
    out.push((ONSET, tr(lang, FlowOnset::KEYS[onset.index()]).to_owned()));
    match onset {
        FlowOnset::AtOnce => {}
        FlowOnset::Behind(at) => out.push((BEHIND, f.result(Quantity::Length, at))),
        FlowOnset::Found(s) | FlowOnset::FoundInPlace(s) => out.extend([
            (STIR, f.result_number(Quantity::Real, s.percent)),
            (RATIO, f.result_number(Quantity::Real, s.ratio)),
        ]),
    }
}
