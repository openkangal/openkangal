// SPDX-License-Identifier: AGPL-3.0-or-later
//! The settings of a fuel that burns in a flow (docs/design/burning.md): a switch, and
//! its rows while it is on.

use crate::analysis::{BurnsBy, FlowFire, FlowFuel, FlowHeat, Flowing, Medium};
use crate::command::{Field, FieldValue};
use crate::i18n::{tr, Lang};

const BURNS: &str = "f_ana_fire";
const FUEL: &str = "f_ana_flame_fuel";
const BY: &str = "f_ana_fire_by";
const IDLE: &str = "f_ana_fire_idle";
const OXYGEN: &str = "f_ana_flame_oxygen";
const SHINES: &str = "f_ana_fire_shines";
const SHINE: &str = "f_ana_fire_shine";

pub(super) fn rows(own: &Flowing, out: &mut Vec<Field>) {
    let row = |key, value| Field { key, value };
    if own.medium != Medium::Air {
        return;
    }
    out.push(row(BURNS, FieldValue::Bool(own.burns.is_some())));
    let Some(b) = own.burns else { return };
    let choice = |options, selected| FieldValue::Choice { options, selected };
    let percent = |part: f64| FieldValue::Number(100.0 * part);
    out.extend([
        row(FUEL, choice(FlowFuel::KEYS, b.fuel as usize)),
        row(IDLE, percent(b.idle)),
        row(OXYGEN, percent(b.oxygen)),
        row(BY, choice(BurnsBy::KEYS, b.by as usize)),
        row(SHINES, FieldValue::Bool(b.shine.is_some())),
    ]);
    if let Some(s) = b.shine {
        out.push(row(SHINE, FieldValue::Number(s)));
    }
}

/// Puts `value` of row `key` into `own`.
pub(super) fn set(own: &mut Flowing, key: &str, value: FieldValue) {
    if let (BURNS, FieldValue::Bool(on)) = (key, value) {
        match on {
            true => own.light(),
            false => own.burns = None,
        }
    }
    let known = own.medium == Medium::Air && own.heat != FlowHeat::None;
    own.burns = own.burns.filter(|_| known);
    let Some(b) = &mut own.burns else { return };
    let within = |v: f64, [least, most]: [f64; 2]| v.clamp(least, most);
    match (key, value) {
        (FUEL, FieldValue::Choice { selected, .. }) => {
            b.fuel = FlowFuel::ALL.get(selected).copied().unwrap_or(b.fuel);
        }
        (BY, FieldValue::Choice { selected, .. }) => {
            b.by = BurnsBy::ALL.get(selected).copied().unwrap_or(b.by);
        }
        (IDLE, FieldValue::Number(v)) if v.is_finite() => {
            b.idle = within(0.01 * v, FlowFire::IDLE);
        }
        (OXYGEN, FieldValue::Number(v)) if v.is_finite() => {
            b.oxygen = within(0.01 * v, FlowFire::OXYGEN);
        }
        (SHINES, FieldValue::Bool(on)) => {
            b.shine = on.then_some(FlowFire::USUAL.shine).flatten();
        }
        (SHINE, FieldValue::Number(v)) if v.is_finite() => {
            b.shine = b.shine.map(|_| within(v, FlowFire::SHINE));
        }
        _ => {}
    }
    if !b.fuel.burns_by(b.by) {
        // Without rates of this kind the next plainer way.
        b.by = match b.fuel.burns_by(BurnsBy::OneStep) {
            true => BurnsBy::OneStep,
            false => BurnsBy::Mixing,
        };
    }
}

/// In words, for the report.
pub(super) fn said(own: &Flowing, lang: Lang) -> Vec<(&'static str, String)> {
    let word = |key| tr(lang, key).to_owned();
    own.burns.map_or_else(Vec::new, |b| {
        vec![
            (FUEL, word(FlowFuel::KEYS[b.fuel as usize])),
            (BY, word(BurnsBy::KEYS[b.by as usize])),
        ]
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_flame_cannot_have_goes() {
        let mut own = Flowing {
            fast: true,
            carries: Some(1e-5),
            ..Flowing::USUAL
        };
        set(&mut own, BURNS, FieldValue::Bool(true));
        assert!(own.burns.is_some() && !own.fast && own.carries.is_none());
        assert_eq!(own.heat, FlowHeat::Carried);
        let two = FieldValue::Choice {
            options: BurnsBy::KEYS,
            selected: 2,
        };
        set(&mut own, BY, two);
        assert_eq!(own.burns.unwrap().by, BurnsBy::TwoSteps);
        for (fuel, by) in [(1, BurnsBy::OneStep), (2, BurnsBy::Mixing)] {
            let fuel = FieldValue::Choice {
                options: FlowFuel::KEYS,
                selected: fuel,
            };
            set(&mut own, FUEL, fuel);
            assert_eq!(own.burns.unwrap().by, by);
        }
        own.medium = Medium::Water;
        set(&mut own, "", FieldValue::Text);
        assert!(own.burns.is_none());
    }

    #[test]
    fn a_row_shows_what_was_typed_into_it() {
        let mut own = Flowing::USUAL;
        own.light();
        for (key, typed, kept) in [
            (IDLE, 12.0, 12.0),
            (OXYGEN, 30.0, 30.0),
            (OXYGEN, 300.0, 100.0),
            (SHINE, 0.6, 0.6),
        ] {
            set(&mut own, key, FieldValue::Number(typed));
            let mut all = Vec::new();
            rows(&own, &mut all);
            let now = all.iter().find(|r| r.key == key).map(|r| r.value);
            let Some(FieldValue::Number(v)) = now else {
                panic!("{key}")
            };
            assert!((v - kept).abs() < 1e-9, "{key}: {v}");
        }
    }
}
