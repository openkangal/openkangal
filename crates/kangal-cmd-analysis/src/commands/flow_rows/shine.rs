// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of walls that shine at each other, and of the sun (docs/design/flow-shine.md).

use super::{choice, number, row};
use crate::analysis::{FlowShine, FlowSun, Flowing, SunBy, SunHere, Toward};
use crate::command::{Field, FieldValue};
use crate::i18n::{tr, Lang};
use crate::units::{NumberFormat, Quantity};

const SHINES: &str = "f_ana_shine";
pub(super) const WALLS: &str = "f_ana_shine_gives";
const SWALLOWS: &str = "f_ana_shine_swallows";
const AROUND: &str = "f_ana_shine_around";
const DEGREES: &str = "f_ana_shine_degrees";
const SUN: &str = "f_ana_sun";
const TOWARDS: [&str; 3] = ["f_ana_sun_x", "f_ana_sun_y", "f_ana_sun_z"];
const STRENGTH: &str = "f_ana_sun_strength";
const LATITUDE: &str = "f_ana_sun_latitude";
const LONGITUDE: &str = "f_ana_sun_longitude";
const DAY: [&str; 3] = ["f_ana_sun_year", "f_ana_sun_month", "f_ana_sun_day"];
const HOUR: &str = "f_ana_sun_hour";
const ZONE: &str = "f_ana_sun_zone";
const HEIGHT: &str = "f_ana_sun_height";
const NORTH: &str = "f_ana_sun_north";
pub(super) const CLOUDS: &str = "f_ana_sun_clouds";
pub(super) const TAKES: &str = "f_ana_sun_takes";
pub(super) const THROUGH: &str = "f_ana_sun_through";

/// Does which way is down say where the sun stands?
pub(super) fn needs_down(own: &Flowing) -> bool {
    let sun = own.shining().and_then(|s| s.sunlight());
    matches!(sun.map(|s| s.by), Some(SunBy::Place(_)))
}

pub(super) fn rows(own: &Flowing, out: &mut Vec<Field>) {
    if !own.takes_shine() {
        return;
    }
    out.push(row(SHINES, FieldValue::Bool(own.shine.is_some())));
    let Some(s) = own.shine else {
        return;
    };
    out.extend([
        number(WALLS, s.walls),
        number(SWALLOWS, s.swallows),
        row(AROUND, FieldValue::Bool(s.around.is_some())),
    ]);
    out.extend(s.around.map(|t| number(DEGREES, t)));
    if !s.is_clear() {
        return;
    }
    out.push(row(
        SUN,
        FieldValue::Choice {
            options: SunBy::KEYS,
            selected: s.sun.map_or(0, |s| s.by.index()),
        },
    ));
    let Some(sun) = s.sun else {
        return;
    };
    match sun.by {
        SunBy::Given { towards, strength } => {
            out.extend(TOWARDS.into_iter().zip(towards).map(|(k, v)| number(k, v)));
            out.push(number(STRENGTH, strength));
        }
        SunBy::Place(p) => {
            let [first, last] = SunHere::YEARS;
            let limits = [[first, last], [1, 12], [1, 31]];
            out.extend([number(LATITUDE, p.latitude), number(LONGITUDE, p.longitude)]);
            out.extend((0..3).map(|k| {
                let [min, max] = limits[k].map(i64::from);
                let value = p.day[k].into();
                row(DAY[k], FieldValue::Integer { value, min, max })
            }));
            out.extend([
                number(HOUR, p.hour),
                number(ZONE, p.zone),
                number(HEIGHT, p.height),
                choice(NORTH, Toward::KEYS, &Toward::ALL, p.north),
                number(CLOUDS, p.clouds),
            ]);
        }
    }
    out.extend([number(TAKES, sun.takes), number(THROUGH, sun.through)]);
}

/// Takes `value` of row `key`, when it is one of these.
pub(super) fn set(own: &mut Flowing, key: &str, value: FieldValue) {
    if let (SHINES, FieldValue::Bool(on)) = (key, value) {
        own.shine = on.then_some(own.shine.unwrap_or(FlowShine::USUAL));
        return;
    }
    let warm = own.temperature;
    let Some(s) = &mut own.shine else {
        return;
    };
    let is_part = |v: f64| (0.0..=1.0).contains(&v);
    match (key, value) {
        (WALLS, FieldValue::Number(v)) if is_part(v) => s.walls = v,
        (SWALLOWS, FieldValue::Number(v)) if v >= 0.0 && v.is_finite() => s.swallows = v,
        (AROUND, FieldValue::Bool(on)) => s.around = on.then_some(warm),
        (DEGREES, FieldValue::Number(v)) if v > -273.15 && v.is_finite() => {
            s.around = s.around.map(|_| v);
        }
        (SUN, FieldValue::Choice { selected, .. }) => {
            let by = match selected {
                0 => {
                    s.sun = None;
                    return;
                }
                1 => SunBy::GIVEN,
                _ => SunBy::Place(SunHere::USUAL),
            };
            let old = s.sun.unwrap_or(FlowSun::USUAL);
            // What was typed stays while the kind does.
            let keeps = s.sun.is_some() && old.by.index() == by.index();
            s.sun = Some(FlowSun {
                by: if keeps { old.by } else { by },
                ..old
            });
        }
        _ => {
            if let Some(sun) = &mut s.sun {
                set_sun(sun, key, value);
            }
        }
    }
}

fn set_sun(sun: &mut FlowSun, key: &str, value: FieldValue) {
    let is_part = |v: f64| (0.0..=1.0).contains(&v);
    match (key, value) {
        (TAKES, FieldValue::Number(v)) if is_part(v) => sun.takes = v,
        (THROUGH, FieldValue::Number(v)) if is_part(v) => sun.through = v,
        _ => match &mut sun.by {
            SunBy::Given { towards, strength } => {
                let FieldValue::Number(v) = value else {
                    return;
                };
                if key == STRENGTH && v >= 0.0 && v.is_finite() {
                    *strength = v;
                }
                if let Some(k) = TOWARDS.iter().position(|t| *t == key) {
                    let mut new = *towards;
                    new[k] = v;
                    // It has to point somewhere.
                    if v.is_finite() && new != [0.0; 3] {
                        *towards = new;
                    }
                }
            }
            SunBy::Place(p) => set_place(p, key, value),
        },
    }
}

fn set_place(p: &mut SunHere, key: &str, value: FieldValue) {
    let within = |v: f64, [least, most]: [f64; 2]| (least..=most).contains(&v);
    match (key, value) {
        (LATITUDE, FieldValue::Number(v)) if within(v, [-90.0, 90.0]) => p.latitude = v,
        (LONGITUDE, FieldValue::Number(v)) if within(v, [-180.0, 180.0]) => p.longitude = v,
        (HOUR, FieldValue::Number(v)) if within(v, [0.0, 24.0]) => p.hour = v,
        (ZONE, FieldValue::Number(v)) if within(v, SunHere::ZONES) => p.zone = v,
        (HEIGHT, FieldValue::Number(v)) if within(v, SunHere::HEIGHTS) => p.height = v,
        (CLOUDS, FieldValue::Number(v)) if within(v, [0.0, 1.0]) => p.clouds = v,
        (NORTH, FieldValue::Choice { selected, .. }) => {
            p.north = Toward::ALL.get(selected).copied().unwrap_or(p.north);
        }
        (key, FieldValue::Integer { value, .. }) => {
            if let Some(k) = DAY.iter().position(|d| *d == key) {
                p.put_day(k, value.clamp(0, 9999) as i32);
            }
        }
        _ => {}
    }
}

/// What is told of it in the report.
pub(super) fn said(
    own: &Flowing,
    (f, lang): (&NumberFormat, Lang),
    out: &mut Vec<(&'static str, String)>,
) {
    let Some(s) = own.shining() else {
        return;
    };
    let number = |v| f.result_number(Quantity::Real, v);
    out.push((WALLS, number(s.walls)));
    if !s.is_clear() {
        out.push((SWALLOWS, number(s.swallows)));
    }
    out.extend(s.around.map(|t| (DEGREES, number(t))));
    let Some(sun) = s.sunlight() else {
        return;
    };
    out.push((SUN, tr(lang, SunBy::KEYS[sun.by.index()]).to_owned()));
    match sun.by {
        SunBy::Given { towards, strength } => {
            out.extend(TOWARDS.into_iter().zip(towards.map(number)));
            out.push((STRENGTH, number(strength)));
        }
        SunBy::Place(p) => {
            out.extend([
                (LATITUDE, number(p.latitude)),
                (LONGITUDE, number(p.longitude)),
            ]);
            out.extend(DAY.into_iter().zip(p.day.map(|v| v.to_string())));
            out.extend([
                (HOUR, number(p.hour)),
                (ZONE, number(p.zone)),
                (HEIGHT, number(p.height)),
                (NORTH, tr(lang, Toward::KEYS[p.north.index()]).to_owned()),
                (CLOUDS, number(p.clouds)),
            ]);
        }
    }
    out.push((TAKES, number(sun.takes)));
    if sun.through != 1.0 {
        out.push((THROUGH, number(sun.through)));
    }
}
