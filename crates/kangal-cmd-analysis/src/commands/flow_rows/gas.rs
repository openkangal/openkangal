// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of a gas that is pressed together: by which law, and what its open ends do to waves
//! (docs/design/flow-gas.md).

use super::{number, row};
use crate::analysis::{Critical, FlowGas, Flowing, GasLaw};
use crate::command::{Field, FieldValue};
use crate::i18n::{tr, Lang};
use crate::units::{NumberFormat, Quantity};

const LAW: &str = "f_ana_gas_law";
pub(super) const WARM: &str = "f_ana_gas_critical_warm";
const PRESSED: &str = "f_ana_gas_critical_bar";
pub(super) const ACENTRIC: &str = "f_ana_gas_acentric";
const QUIET: &str = "f_ana_gas_quiet";
const HOLDS: &str = "f_ana_gas_holds";

/// Pa in a bar.
const BAR: f64 = 1e5;

/// Do waves come to an open end in it? Those round bodies leave with the stream.
fn has_waves(own: &Flowing, through: bool) -> bool {
    through && own.time.is_some()
}

/// `through`: it runs through bodies, from end to end.
pub(super) fn rows(own: &Flowing, through: bool, out: &mut Vec<Field>) {
    if !own.fast || own.burns.is_some() {
        return;
    }
    // Where only one law holds there is nothing to choose.
    if !own.needs_dense() {
        out.push(row(
            LAW,
            FieldValue::Choice {
                options: GasLaw::KEYS,
                selected: usize::from(own.gas.law != GasLaw::Thin),
            },
        ));
    }
    if let GasLaw::Dense(c) = own.gas.law {
        out.extend([
            number(WARM, c.temperature),
            number(PRESSED, c.pressure / BAR),
            number(ACENTRIC, c.acentric),
        ]);
    }
    if has_waves(own, through) {
        out.push(row(QUIET, FieldValue::Bool(own.gas.quiet.is_some())));
        out.extend(own.gas.quiet.map(|v| number(HOLDS, v)));
    }
}

/// Takes `value` of row `key`, when it is one of these.
pub(super) fn set(own: &mut Flowing, key: &str, value: FieldValue) {
    match (key, value) {
        (LAW, FieldValue::Choice { selected, .. }) => {
            own.gas.law = match (selected, own.gas.law) {
                (0, _) if !own.needs_dense() => GasLaw::Thin,
                // Its numbers stay while the law does.
                (_, law @ GasLaw::Dense(_)) => law,
                _ => GasLaw::Dense(own.medium.usual_critical()),
            };
        }
        (QUIET, FieldValue::Bool(on)) => {
            own.gas.quiet = on.then_some(FlowGas::USUAL_HOLD);
        }
        (HOLDS, FieldValue::Number(v)) if v >= 0.0 && v.is_finite() => {
            own.gas.quiet = own.gas.quiet.map(|_| v);
        }
        (key, FieldValue::Number(v)) => {
            let GasLaw::Dense(c) = &mut own.gas.law else {
                return;
            };
            let [least, most] = Critical::ACENTRIC;
            match key {
                WARM if v > 0.0 && v.is_finite() => c.temperature = v,
                PRESSED if v > 0.0 && v.is_finite() => c.pressure = v * BAR,
                ACENTRIC if (least..=most).contains(&v) => c.acentric = v,
                _ => {}
            }
        }
        _ => {}
    }
}

/// What is not as usual, for the report.
pub(super) fn said(
    own: &Flowing,
    through: bool,
    (f, lang): (&NumberFormat, Lang),
    out: &mut Vec<(&'static str, String)>,
) {
    if !own.fast || own.burns.is_some() {
        return;
    }
    let number = |v| f.result_number(Quantity::Real, v);
    if let GasLaw::Dense(c) = own.gas.law {
        out.extend([
            (LAW, tr(lang, GasLaw::KEYS[1]).to_owned()),
            (WARM, f.result(Quantity::Temperature, c.temperature)),
            (PRESSED, number(c.pressure / BAR)),
            (ACENTRIC, number(c.acentric)),
        ]);
    }
    if has_waves(own, through) {
        out.extend(own.gas.quiet.map(|v| (HOLDS, number(v))));
    }
}
