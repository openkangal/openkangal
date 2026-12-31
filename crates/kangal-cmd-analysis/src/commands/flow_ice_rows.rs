// SPDX-License-Identifier: AGPL-3.0-or-later
//! The settings of a stream for the ice its cloud leaves on the bodies (docs/design/flow-ice.md):
//! a switch, and its rows while it is on.

use super::flow_carried_rows::{count, row, within};
use crate::analysis::{FlowHeat, FlowIce, Flowing};
use crate::analysis_sensors::ZERO_CELSIUS;
use crate::command::{Field, FieldValue};
use crate::i18n::{tr, Lang};
use crate::units::{NumberFormat, Quantity};

const ICE: &str = "f_ana_ice";
const DIAMETER: &str = "f_ana_ice_diameter";
const DIFFER: &str = "f_ana_ice_differ";
const EVENNESS: &str = "f_ana_ice_evenness";
const WATER: &str = "f_ana_ice_water";
const MOIST: &str = "f_ana_ice_moist";
const MINUTES: &str = "f_ana_ice_minutes";
const SHOTS: &str = "f_ana_ice_shots";
const BY_NOSE: &str = "f_ana_ice_by_nose";
const NOSE: &str = "f_ana_ice_nose";
const COLD: &str = "f_ana_ice_cold";
pub(super) const BODY_AT: &str = "f_ana_ice_body_at";

/// How alike drops that differ are, to begin with.
const ALIKE: f64 = 3.0;

/// Of a stream around bodies.
pub(super) fn rows(own: &Flowing, out: &mut Vec<Field>) {
    out.push(row(ICE, FieldValue::Bool(own.ice.is_some())));
    let Some(i) = own.ice else { return };
    out.extend([
        row(WATER, FieldValue::Number(i.water)),
        row(DIAMETER, FieldValue::Number(i.diameter)),
        row(MINUTES, FieldValue::Number(i.minutes)),
        count(SHOTS, i.shots, FlowIce::SHOTS),
        row(DIFFER, FieldValue::Bool(i.evenness.is_some())),
    ]);
    out.extend(i.evenness.map(|e| row(EVENNESS, FieldValue::Number(e))));
    out.extend([
        row(MOIST, FieldValue::Number(100.0 * i.moist)),
        row(BY_NOSE, FieldValue::Bool(i.nose.is_some())),
    ]);
    out.extend(i.nose.map(|d| row(NOSE, FieldValue::Length(d))));
    out.push(row(COLD, FieldValue::Bool(i.body_at.is_some())));
    let at = i.body_at.map(|t| FieldValue::Number(t + ZERO_CELSIUS));
    out.extend(at.map(|v| row(BODY_AT, v)));
}

/// Puts `value` of row `key` into `own`.
pub(super) fn set(own: &mut Flowing, key: &str, value: FieldValue) {
    if let (ICE, FieldValue::Bool(on)) = (key, value) {
        own.ice = on.then_some(FlowIce::USUAL);
        if on {
            // It wants the exchange of heat at the walls, and air that is cold.
            if own.heat == FlowHeat::None {
                own.heat = FlowHeat::Carried;
            }
            if own.temperature > 0.0 {
                own.temperature = FlowIce::AIR;
            }
        }
        return;
    }
    let Some(i) = &mut own.ice else { return };
    let above = |v: f64| v.is_finite() && v > 0.0;
    match (key, value) {
        (DIAMETER, FieldValue::Number(v)) if above(v) => i.diameter = v,
        (WATER, FieldValue::Number(v)) if above(v) => i.water = v,
        (MINUTES, FieldValue::Number(v)) if above(v) => i.minutes = v,
        (MOIST, FieldValue::Number(v)) if v.is_finite() => i.moist = (0.01 * v).clamp(0.0, 1.0),
        (SHOTS, FieldValue::Integer { value, .. }) => i.shots = within(value, FlowIce::SHOTS),
        (DIFFER, FieldValue::Bool(on)) => i.evenness = on.then_some(ALIKE),
        (EVENNESS, FieldValue::Number(v)) if v.is_finite() => {
            let [low, high] = FlowIce::EVENNESS;
            i.evenness = i.evenness.map(|_| v.clamp(low, high));
        }
        (BY_NOSE, FieldValue::Bool(on)) => i.nose = on.then_some(FlowIce::NOSE),
        (NOSE, FieldValue::Length(v)) if above(v) => i.nose = i.nose.map(|_| v),
        (COLD, FieldValue::Bool(on)) => i.body_at = on.then_some(FlowIce::COLD),
        (BODY_AT, FieldValue::Number(v)) if v > 0.0 && v < ZERO_CELSIUS => {
            i.body_at = i.body_at.map(|_| v - ZERO_CELSIUS);
        }
        _ => {}
    }
}

/// In words, for the report.
pub(super) fn said(own: &Flowing, f: &NumberFormat, lang: Lang) -> Vec<(&'static str, String)> {
    let Some(i) = own.ice else { return Vec::new() };
    let number = |v| f.result_number(Quantity::Real, v);
    let mut out = vec![
        (ICE, tr(lang, "ana_yes").to_owned()),
        (WATER, number(i.water)),
        (DIAMETER, number(i.diameter)),
        (MINUTES, number(i.minutes)),
        (SHOTS, i.shots.to_string()),
    ];
    out.extend(i.evenness.map(|e| (EVENNESS, number(e))));
    out.push((MOIST, number(100.0 * i.moist)));
    out.extend(i.nose.map(|d| (NOSE, f.result(Quantity::Length, d))));
    let at = i
        .body_at
        .map(|t| f.result(Quantity::Temperature, t + ZERO_CELSIUS));
    out.extend(at.map(|t| (BODY_AT, t)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ice_brings_cold_air_and_heat() {
        let mut own = Flowing::USUAL;
        set(&mut own, ICE, FieldValue::Bool(true));
        assert_eq!((own.temperature, own.heat), (-10.0, FlowHeat::Carried));
        let keys = |own: &Flowing| {
            let mut all = Vec::new();
            rows(own, &mut all);
            all.iter().map(|f| f.key).collect::<Vec<_>>()
        };
        assert!(!keys(&own).contains(&NOSE) && !keys(&own).contains(&BODY_AT));
        for key in [BY_NOSE, COLD, DIFFER] {
            set(&mut own, key, FieldValue::Bool(true));
        }
        for key in [NOSE, BODY_AT, EVENNESS] {
            assert!(keys(&own).contains(&key), "{key}");
        }
        // A body above freezing is no cold body, and no cloud is without water.
        let before = own;
        set(&mut own, BODY_AT, FieldValue::Number(280.0));
        set(&mut own, WATER, FieldValue::Number(0.0));
        assert_eq!(own, before);
        set(&mut own, MOIST, FieldValue::Number(80.0));
        assert!((own.ice.unwrap().moist - 0.8).abs() < 1e-12);
    }
}
