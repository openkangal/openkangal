// SPDX-License-Identifier: AGPL-3.0-or-later
//! The settings of a flow for its course over time, a substance and grains in
//! it (flow_grain_rows.rs; docs/design/flow-case.md): each a switch, and its rows while it is on.

use super::flow_grain_rows as grains;
use super::flow_ice_rows as ice;
use super::flow_time_rows as steps;
use crate::analysis::{FlowOverTime, Flowing};
use crate::analysis_sensors::ZERO_CELSIUS;
use crate::command::{Field, FieldValue};

const OVER_TIME: &str = "f_ana_flow_over_time";
const RUNS: &str = "f_ana_flow_runs";
const STEPS: &str = "f_ana_flow_steps";
const KEPT: &str = "f_ana_flow_kept";
const FROM_REST: &str = "f_ana_flow_from_rest";
const BODIES_OWN: &str = "f_ana_flow_bodies_own";
pub(super) const BODIES_AT: &str = "f_ana_flow_bodies_at";
const CARRIES: &str = "f_ana_flow_carries";
const SPREADS: &str = "f_ana_flow_spreads";

/// °C.
const ROOM: f64 = 20.0;

pub(super) fn row(key: &'static str, value: FieldValue) -> Field {
    Field { key, value }
}

pub(super) fn count(key: &'static str, value: u32, limits: [u32; 2]) -> Field {
    let [min, max] = limits.map(i64::from);
    let value = value.into();
    row(key, FieldValue::Integer { value, min, max })
}

/// `around`: it is a stream around bodies.
pub(super) fn rows(own: &Flowing, around: bool, out: &mut Vec<Field>) {
    if own.burns.is_none() {
        time_and_substance(own, around, out);
    }
    grains::rows(own, out);
    if around {
        ice::rows(own, out);
    }
}

/// Neither goes with a fuel that burns.
fn time_and_substance(own: &Flowing, around: bool, out: &mut Vec<Field>) {
    out.push(row(OVER_TIME, FieldValue::Bool(own.time.is_some())));
    if let Some(t) = own.time {
        out.extend([
            row(RUNS, FieldValue::Number(t.runs)),
            count(STEPS, t.steps, FlowOverTime::STEPS),
            count(KEPT, t.kept, FlowOverTime::KEPT),
            row(FROM_REST, FieldValue::Bool(t.from_rest)),
        ]);
        steps::rows(&t, (around, !own.fast), out);
        if own.warms_solid() {
            out.push(row(BODIES_OWN, FieldValue::Bool(t.bodies_at.is_some())));
            let at = t.bodies_at.map(|c| FieldValue::Number(c + ZERO_CELSIUS));
            out.extend(at.map(|v| row(BODIES_AT, v)));
        }
    }
    out.push(row(CARRIES, FieldValue::Bool(own.carries.is_some())));
    if let Some(v) = own.carries {
        out.push(row(SPREADS, FieldValue::Number(1e9 * v)));
    }
}

/// Puts `value` of row `key` into `own`.
pub(super) fn set(own: &mut Flowing, key: &str, value: FieldValue) {
    match (key, value) {
        (OVER_TIME, FieldValue::Bool(on)) => own.time = on.then_some(FlowOverTime::USUAL),
        (CARRIES, FieldValue::Bool(on)) => {
            own.carries = on.then(|| own.medium.usual_spread());
        }
        (SPREADS, FieldValue::Number(v)) if v > 0.0 && v.is_finite() => {
            own.carries = own.carries.map(|_| v / 1e9);
        }
        _ => {}
    }
    let sound = own.medium.usual_sound();
    if let Some(t) = &mut own.time {
        set_time(t, key, value);
        steps::set(t, key, value, sound);
    }
    grains::set(own, key, value);
    ice::set(own, key, value);
}

pub(super) fn within(value: i64, limits: [u32; 2]) -> u32 {
    let [least, most] = limits.map(i64::from);
    value.clamp(least, most) as u32
}

fn set_time(t: &mut FlowOverTime, key: &str, value: FieldValue) {
    match (key, value) {
        (RUNS, FieldValue::Number(v)) if v > 0.0 && v.is_finite() => t.runs = v,
        (STEPS, FieldValue::Integer { value, .. }) => t.steps = within(value, FlowOverTime::STEPS),
        (KEPT, FieldValue::Integer { value, .. }) => t.kept = within(value, FlowOverTime::KEPT),
        (FROM_REST, FieldValue::Bool(on)) => t.from_rest = on,
        (BODIES_OWN, FieldValue::Bool(on)) => t.bodies_at = on.then_some(ROOM),
        (BODIES_AT, FieldValue::Number(v)) if v > 0.0 && v.is_finite() => {
            t.bodies_at = t.bodies_at.map(|_| v - ZERO_CELSIUS);
        }
        _ => {}
    }
}
