// SPDX-License-Identifier: AGPL-3.0-or-later
//! The settings of a flow for the air of a room (docs/design/air-of-rooms.md): the gases that
//! mix into it, how old it is, and the people in it. Each is a switch with its rows.

use crate::analysis::{CarriedGas, FlowDraught, FlowGases, FlowHeat, FlowPeople, Flowing};
use crate::command::{Field, FieldValue};
use crate::i18n::{tr, Lang};
use crate::units::{NumberFormat, Quantity};

const MIXES: &str = "f_ana_air_mixes";
const GASES: [&str; 3] = ["f_ana_air_gas_1", "f_ana_air_gas_2", "f_ana_air_gas_3"];
const WEIGHS: &str = "f_ana_air_weighs";
const AGE: &str = "f_ana_air_age_asked";
const PEOPLE: &str = "f_ana_air_people";
const MET: &str = "f_ana_air_met";
const WORK: &str = "f_ana_air_work";
const CLO: &str = "f_ana_air_clo";
const HUMIDITY: &str = "f_ana_air_humidity";
const DRAUGHT: &str = "f_ana_air_draught_by";

/// `room`: it goes through a part.
pub(super) fn rows(own: &Flowing, room: bool, out: &mut Vec<Field>) {
    let row = |key, value| Field { key, value };
    let number = |key, v| row(key, FieldValue::Number(v));
    if own.is_room_air() {
        out.push(row(MIXES, FieldValue::Bool(own.gases.is_some())));
    }
    if let Some(g) = own.gases {
        out.extend(GASES.into_iter().zip(g.kinds).map(|(key, kind)| {
            let selected = CarriedGas::ALL.iter().position(|k| *k == kind).unwrap_or(0);
            let options = CarriedGas::KEYS;
            row(key, FieldValue::Choice { options, selected })
        }));
        out.push(row(WEIGHS, FieldValue::Bool(g.weighs)));
    }
    if !room || own.fast || own.burns.is_some() {
        return;
    }
    out.push(row(AGE, FieldValue::Bool(own.age)));
    if !own.is_room_air() || own.heat == FlowHeat::None {
        return;
    }
    out.push(row(PEOPLE, FieldValue::Bool(own.people.is_some())));
    let Some(p) = own.people else { return };
    out.extend([number(MET, p.met), number(WORK, p.work), number(CLO, p.clo)]);
    if own.gases.is_none_or(|g| g.water().is_none()) {
        out.push(number(HUMIDITY, 100.0 * p.humidity));
    }
    out.push(row(
        DRAUGHT,
        FieldValue::Choice {
            options: FlowDraught::KEYS,
            selected: p.draught as usize,
        },
    ));
}

/// Puts `value` of row `key` into `own`; what its air cannot be asked for any more goes.
pub(super) fn set(own: &mut Flowing, key: &str, value: FieldValue) {
    match (key, value) {
        (MIXES, FieldValue::Bool(on)) => own.gases = on.then_some(FlowGases::USUAL),
        (AGE, FieldValue::Bool(on)) => own.age = on,
        (PEOPLE, FieldValue::Bool(on)) => own.people = on.then_some(FlowPeople::USUAL),
        _ => {}
    }
    if let Some(g) = &mut own.gases {
        set_gases(g, key, value);
    }
    if let Some(p) = &mut own.people {
        set_people(p, key, value);
    }
    own.settle_air();
}

/// A gas that stands elsewhere already changes places with this one, and one always stays.
fn set_gases(g: &mut FlowGases, key: &str, value: FieldValue) {
    match value {
        FieldValue::Bool(on) if key == WEIGHS => g.weighs = on,
        FieldValue::Choice { selected, .. } => {
            let Some(row) = GASES.iter().position(|k| *k == key) else {
                return;
            };
            let Some(new) = CarriedGas::ALL.get(selected).copied() else {
                return;
            };
            let mut kinds = g.kinds;
            let old = std::mem::replace(&mut kinds[row], new);
            let twice = (0..kinds.len()).find(|k| *k != row && kinds[*k] == new);
            if let Some(k) = twice.filter(|_| new != CarriedGas::None) {
                kinds[k] = old;
            }
            if kinds.iter().any(|k| *k != CarriedGas::None) {
                g.kinds = kinds;
            }
        }
        _ => {}
    }
}

fn set_people(p: &mut FlowPeople, key: &str, value: FieldValue) {
    let within = |v: f64, [least, most]: [f64; 2]| v.clamp(least, most);
    match (key, value) {
        (DRAUGHT, FieldValue::Choice { selected, .. }) => {
            p.draught = FlowDraught::ALL.get(selected).copied().unwrap_or(p.draught);
        }
        (_, FieldValue::Number(v)) if v.is_finite() => match key {
            MET => {
                p.met = within(v, FlowPeople::MET);
                p.work = p.work.min(0.5 * p.met);
            }
            // More than half of it no body gives as work.
            WORK => p.work = within(v, [0.0, 0.5 * p.met]),
            CLO => p.clo = within(v, FlowPeople::CLO),
            HUMIDITY => p.humidity = within(0.01 * v, [0.0, 1.0]),
            _ => {}
        },
        _ => {}
    }
}

/// In words, for the report.
pub(super) fn said(own: &Flowing, f: &NumberFormat, lang: Lang) -> Vec<(&'static str, String)> {
    let word = |key| tr(lang, key).to_owned();
    let number = |v| f.result_number(Quantity::Real, v);
    let mut out = Vec::new();
    if let Some(g) = own.gases {
        let names: Vec<String> = (g.used())
            .filter_map(|(_, k)| CarriedGas::ALL.iter().position(|a| *a == k))
            .map(|k| word(CarriedGas::KEYS[k]))
            .collect();
        out.push((MIXES, names.join(", ")));
    }
    if let Some(p) = own.people {
        out.push((MET, number(p.met)));
        out.push((CLO, number(p.clo)));
        if own.gases.is_none_or(|g| g.water().is_none()) {
            out.push((HUMIDITY, number(100.0 * p.humidity)));
        }
        out.push((DRAUGHT, word(FlowDraught::KEYS[p.draught as usize])));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pick(own: &mut Flowing, row: usize, kind: CarriedGas) {
        let selected = CarriedGas::ALL.iter().position(|k| *k == kind).unwrap();
        let options = CarriedGas::KEYS;
        set(own, GASES[row], FieldValue::Choice { options, selected });
    }

    #[test]
    fn gases_change_places_and_one_stays() {
        let mut own = Flowing::USUAL;
        set(&mut own, MIXES, FieldValue::Bool(true));
        pick(&mut own, 1, CarriedGas::CarbonDioxide);
        pick(&mut own, 0, CarriedGas::CarbonDioxide);
        let kinds = own.gases.unwrap().kinds;
        assert_eq!(
            kinds,
            [
                CarriedGas::CarbonDioxide,
                CarriedGas::Water,
                CarriedGas::None
            ]
        );
        pick(&mut own, 0, CarriedGas::None);
        pick(&mut own, 1, CarriedGas::None);
        assert_eq!(own.gases.unwrap().water(), Some(0), "the last one stays");
    }

    #[test]
    fn people_are_asked_only_where_it_is_warm() {
        let mut own = Flowing::USUAL;
        set(&mut own, PEOPLE, FieldValue::Bool(true));
        assert!(own.people.is_none());
        own.heat = FlowHeat::Rising;
        set(&mut own, PEOPLE, FieldValue::Bool(true));
        for (key, typed, kept) in [
            (MET, 1.6, 1.6),
            (MET, 9.0, 4.0),
            (CLO, 0.5, 0.5),
            (WORK, 0.2, 0.2),
            (HUMIDITY, 40.0, 40.0),
        ] {
            set(&mut own, key, FieldValue::Number(typed));
            let mut all = Vec::new();
            rows(&own, true, &mut all);
            let now = all.iter().find(|r| r.key == key).map(|r| r.value);
            let Some(FieldValue::Number(v)) = now else {
                panic!("{key}")
            };
            assert!((v - kept).abs() < 1e-9, "{key}: {v}");
        }
        // Vapour that is carried says the humidity itself.
        set(&mut own, MIXES, FieldValue::Bool(true));
        let mut all = Vec::new();
        rows(&own, true, &mut all);
        assert!(all.iter().all(|r| r.key != HUMIDITY));
        own.heat = FlowHeat::None;
        set(&mut own, "", FieldValue::Text);
        assert!(own.people.is_none() && own.gases.is_some());
    }
}
