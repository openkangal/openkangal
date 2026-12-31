// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of what flows: the fluid with its own values, how warm it is and under
//! what pressure.

use super::{number, row};
use crate::analysis::{FlowHeat, Flowing, GasLaw, Medium, OwnFluid};
use crate::analysis_sensors::ZERO_CELSIUS;
use crate::command::{Field, FieldValue};
use crate::i18n::{tr, Lang};
use crate::units::{NumberFormat, Quantity};

const MEDIUM: &str = "f_ana_medium";
const DENSITY: &str = "f_ana_fluid_density";
const VISCOSITY: &str = "f_ana_fluid_viscosity";
const CONDUCTIVITY: &str = "f_ana_fluid_conductivity";
const CAPACITY: &str = "f_ana_fluid_capacity";
const EXPANSION: &str = "f_ana_fluid_expansion";
pub(super) const DEGREES: &str = "f_ana_fluid_degrees";
pub(super) const PRESSURE: &str = "f_ana_fluid_bar";
/// Fills in the two rows above it.
pub(super) const HEIGHT: &str = "f_ana_fluid_height";
/// The standard atmosphere is told between these, m.
const HEIGHTS: std::ops::RangeInclusive<f64> = -500.0..=20_000.0;
const FAST: &str = "f_ana_fluid_fast";

/// Pa in a bar.
const BAR: f64 = 1e5;

/// What the number of row `key` measures.
pub(in crate::commands) fn quantity_of(key: &str) -> Option<Quantity> {
    let warm = [
        DEGREES,
        super::gas::WARM,
        crate::commands::flow_carried_rows::BODIES_AT,
        crate::commands::flow_ice_rows::BODY_AT,
    ];
    warm.contains(&key).then_some(Quantity::Temperature)
}

pub(super) fn rows(own: &Flowing, out: &mut Vec<Field>) {
    let (options, selected) = (Medium::KEYS, own.medium.index());
    out.push(row(MEDIUM, FieldValue::Choice { options, selected }));
    out.push(number(DEGREES, own.temperature + ZERO_CELSIUS));
    match own.medium {
        Medium::Own(f) => {
            out.push(number(DENSITY, f.density));
            if !own.fast {
                super::shear::rows(own, out);
            }
            if own.sheared().is_none() {
                out.push(number(VISCOSITY, 1e3 * f.viscosity));
            }
            // Work warms and cools a gas that is pressed together.
            if own.heat != FlowHeat::None || own.fast {
                out.push(number(CONDUCTIVITY, f.conductivity));
                out.push(number(CAPACITY, f.heat_capacity));
            }
            if own.heat == FlowHeat::Rising {
                out.push(number(EXPANSION, f.expansion));
            }
        }
        // The density of a gas hangs on it, and whether a liquid boils.
        _ => out.push(number(PRESSURE, own.pressure / BAR)),
    }
    if own.medium == Medium::Air {
        out.push(number(HEIGHT, own.above_sea().round()));
    }
    if own.takes_fast() && own.burns.is_none() {
        out.push(row(FAST, FieldValue::Bool(own.fast)));
        if own.fast && own.medium != Medium::Air {
            out.push(number(PRESSURE, own.pressure / BAR));
        }
    }
}

/// Takes `value` of row `key`, when it is one of these.
pub(super) fn set(own: &mut Flowing, key: &str, value: FieldValue) {
    match (key, value) {
        (MEDIUM, FieldValue::Choice { selected, .. }) if selected != own.medium.index() => {
            own.medium = Medium::of_index(selected);
            own.gas.law = GasLaw::Thin;
            own.put_fast(own.fast);
        }
        (FAST, FieldValue::Bool(on)) => own.put_fast(on),
        (HEIGHT, FieldValue::Number(v)) if HEIGHTS.contains(&v) && own.medium == Medium::Air => {
            own.put_above_sea(v);
        }
        (EXPANSION, FieldValue::Number(v)) if v.is_finite() => {
            if let Medium::Own(f) = &mut own.medium {
                f.expansion = v;
            }
        }
        (key, FieldValue::Number(v)) if v.is_finite() && v > 0.0 => match key {
            DEGREES => own.temperature = v - ZERO_CELSIUS,
            PRESSURE => own.pressure = v * BAR,
            key => {
                if let Medium::Own(f) = &mut own.medium {
                    set_fluid(f, key, v);
                }
                own.put_fast(own.fast);
            }
        },
        _ => {}
    }
}

fn set_fluid(f: &mut OwnFluid, key: &str, v: f64) {
    match key {
        DENSITY => f.density = v,
        VISCOSITY => f.viscosity = v / 1e3,
        CONDUCTIVITY => f.conductivity = v,
        CAPACITY => f.heat_capacity = v,
        _ => {}
    }
}

pub(super) fn said(
    own: &Flowing,
    f: &NumberFormat,
    lang: Lang,
    out: &mut Vec<(&'static str, String)>,
) {
    let word = |key: &str| tr(lang, key).to_owned();
    out.push((MEDIUM, word(Medium::KEYS[own.medium.index()])));
    super::shear::said(own, f, lang, out);
    let kelvin = own.temperature + ZERO_CELSIUS;
    out.push((DEGREES, f.result(Quantity::Temperature, kelvin)));
    if own.medium == Medium::Air {
        out.push((
            PRESSURE,
            f.result_number(Quantity::Real, own.pressure / BAR),
        ));
    }
    if own.fast {
        out.push((FAST, word("ana_yes")));
    }
}
