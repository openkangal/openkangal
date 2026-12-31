// SPDX-License-Identifier: AGPL-3.0-or-later
//! The settings of a flow for what its grains do beside flying (docs/design/flow-sprays.md):
//! a switch, and its rows while it is on.

use super::flow_carried_rows::row;
use crate::analysis::{
    DropLiquid, FlowGrains, FlowHeat, Flowing, GrainActs, GrainDrops, GrainWear, OwnLiquid,
};
use crate::command::{Field, FieldValue};
use crate::i18n::{tr, Lang};
use crate::units::{NumberFormat, Quantity};

const ACTS: &str = "f_ana_grain_acts";
const AMOUNT: &str = "f_ana_grain_amount";
const PUSHES: &str = "f_ana_grain_pushes";
const CAPACITY: &str = "f_ana_grain_capacity";
const WEARS: &str = "f_ana_grain_wears";
const HARDNESS: &str = "f_ana_grain_hardness";
const CONSTANT: &str = "f_ana_grain_constant";
const DROPS: &str = "f_ana_grain_drops";
const LIQUID: &str = "f_ana_drop_liquid";
const DRIES: &str = "f_ana_drop_dries";
const BREAKS: &str = "f_ana_drop_breaks";
const JOINS: &str = "f_ana_drop_joins";
const JOINS_AT: &str = "f_ana_drop_joins_at";

/// The values of a liquid of one's own: the row, how many of its units make one of the file,
/// and where it stands.
type OfLiquid = (&'static str, f64, fn(&mut OwnLiquid) -> &mut f64);
const OWN: [OfLiquid; 8] = [
    ("f_ana_drop_viscosity", 1.0, |l| &mut l.viscosity),
    ("f_ana_drop_tension", 1.0, |l| &mut l.tension),
    ("f_ana_drop_capacity", 1.0, |l| &mut l.heat_capacity),
    ("f_ana_drop_latent", 1e-3, |l| &mut l.latent),
    ("f_ana_drop_boils", 1.0, |l| &mut l.boils_at),
    ("f_ana_drop_molar", 1.0, |l| &mut l.molar_mass),
    ("f_ana_drop_vapour", 1.0, |l| &mut l.vapour_capacity),
    ("f_ana_drop_spreads", 1e6, |l| &mut l.spreads),
];

/// Behind the rows of the grains of `own`.
pub(super) fn rows(own: &Flowing, g: &FlowGrains, out: &mut Vec<Field>) {
    out.push(row(ACTS, FieldValue::Bool(g.acts.is_some())));
    let Some(a) = g.acts else { return };
    let warm = own.heat != FlowHeat::None;
    out.extend([
        row(AMOUNT, FieldValue::Number(a.amount)),
        row(PUSHES, FieldValue::Bool(a.pushes)),
    ]);
    if warm && a.drops.is_none() {
        out.push(row(CAPACITY, FieldValue::Number(a.capacity)));
    }
    out.push(row(WEARS, FieldValue::Bool(a.wear.is_some())));
    if let Some(w) = a.wear {
        out.extend([
            row(HARDNESS, FieldValue::Number(w.hardness)),
            row(CONSTANT, FieldValue::Number(w.constant)),
        ]);
    }
    out.push(row(DROPS, FieldValue::Bool(a.drops.is_some())));
    let Some(d) = a.drops else { return };
    let liquid = FieldValue::Choice {
        options: DropLiquid::KEYS,
        selected: d.liquid.index(),
    };
    out.push(row(LIQUID, liquid));
    if let DropLiquid::Own(mut l) = d.liquid {
        out.extend(OWN.map(|(key, per, at)| row(key, FieldValue::Number(per * *at(&mut l)))));
    }
    if warm || d.dries {
        out.push(row(DRIES, FieldValue::Bool(d.dries)));
    }
    out.extend([
        row(BREAKS, FieldValue::Bool(d.breaks)),
        row(JOINS, FieldValue::Bool(d.joins.is_some())),
    ]);
    out.extend(d.joins.map(|w| row(JOINS_AT, FieldValue::Number(w))));
}

/// Puts `value` of row `key` into `g`.
pub(super) fn set(g: &mut FlowGrains, key: &str, value: FieldValue) {
    if let (ACTS, FieldValue::Bool(on)) = (key, value) {
        g.acts = on.then_some(GrainActs::USUAL);
        return;
    }
    let Some(a) = &mut g.acts else { return };
    match (key, value) {
        (PUSHES, FieldValue::Bool(on)) => a.pushes = on,
        (WEARS, FieldValue::Bool(on)) => a.wear = on.then_some(GrainWear::USUAL),
        (DROPS, FieldValue::Bool(on)) => {
            a.drops = on.then_some(GrainDrops::USUAL);
            // They were of sand.
            if on && g.density == FlowGrains::USUAL.density {
                g.density = GrainDrops::DENSITY;
            }
        }
        (AMOUNT, FieldValue::Number(v)) if is_above(v) => a.amount = v,
        (CAPACITY, FieldValue::Number(v)) if is_above(v) => a.capacity = v,
        _ => {}
    }
    if let (Some(w), FieldValue::Number(v)) = (&mut a.wear, value) {
        match key {
            HARDNESS if is_above(v) => w.hardness = v,
            CONSTANT if is_above(v) => w.constant = v,
            _ => {}
        }
    }
    if let Some(d) = &mut a.drops {
        set_drops(d, key, value);
    }
}

fn is_above(v: f64) -> bool {
    v.is_finite() && v > 0.0
}

fn set_drops(d: &mut GrainDrops, key: &str, value: FieldValue) {
    match (key, value) {
        (LIQUID, FieldValue::Choice { selected, .. }) if selected != d.liquid.index() => {
            d.liquid = DropLiquid::of_index(selected);
        }
        (DRIES, FieldValue::Bool(on)) => d.dries = on,
        (BREAKS, FieldValue::Bool(on)) => d.breaks = on,
        (JOINS, FieldValue::Bool(on)) => d.joins = on.then_some(GrainDrops::JOINS),
        (JOINS_AT, FieldValue::Number(v)) if is_above(v) => d.joins = d.joins.map(|_| v),
        (key, FieldValue::Number(v)) => {
            let DropLiquid::Own(l) = &mut d.liquid else {
                return;
            };
            let Some((_, per, at)) = OWN.iter().find(|o| o.0 == key) else {
                return;
            };
            let before = *l;
            *at(l) = v / per;
            if !l.is_usable() {
                *l = before;
            }
        }
        _ => {}
    }
}

/// In words, for the report.
pub(super) fn said(g: &FlowGrains, f: &NumberFormat, lang: Lang) -> Vec<(&'static str, String)> {
    let Some(a) = g.acts else { return Vec::new() };
    let number = |v| f.result_number(Quantity::Real, v);
    let yes = || tr(lang, "ana_yes").to_owned();
    let mut out = vec![(AMOUNT, number(a.amount))];
    out.extend(a.pushes.then(|| (PUSHES, yes())));
    if let Some(w) = a.wear {
        out.push((HARDNESS, number(w.hardness)));
        out.push((CONSTANT, number(w.constant)));
    }
    let Some(d) = a.drops else { return out };
    let liquid = tr(lang, DropLiquid::KEYS[d.liquid.index()]);
    out.push((LIQUID, liquid.to_owned()));
    if let DropLiquid::Own(mut l) = d.liquid {
        out.extend(OWN.map(|(key, per, at)| (key, number(per * *at(&mut l)))));
    }
    out.extend(d.dries.then(|| (DRIES, yes())));
    out.extend(d.breaks.then(|| (BREAKS, yes())));
    out.extend(d.joins.map(|w| (JOINS_AT, number(w))));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(own: &Flowing) -> Vec<&'static str> {
        let mut all = Vec::new();
        rows(own, &own.grains.unwrap(), &mut all);
        all.iter().map(|f| f.key).collect()
    }

    #[test]
    fn drops_bring_their_rows() {
        let mut own = Flowing {
            grains: Some(FlowGrains::USUAL),
            ..Flowing::USUAL
        };
        assert_eq!(keys(&own), [ACTS]);
        let mut g = FlowGrains::USUAL;
        set(&mut g, ACTS, FieldValue::Bool(true));
        set(&mut g, DROPS, FieldValue::Bool(true));
        set(&mut g, WEARS, FieldValue::Bool(true));
        set(&mut g, HARDNESS, FieldValue::Number(-1.0));
        set(&mut g, HARDNESS, FieldValue::Number(2.0));
        let another = FieldValue::Choice {
            options: DropLiquid::KEYS,
            selected: 1,
        };
        set(&mut g, LIQUID, another);
        set(&mut g, "f_ana_drop_latent", FieldValue::Number(850.0));
        set(&mut g, "f_ana_drop_tension", FieldValue::Number(0.0));
        own.grains = Some(g);
        let a = g.acts.unwrap();
        assert_eq!((g.density, a.wear.unwrap().hardness), (997.0, 2.0));
        let DropLiquid::Own(l) = a.drops.unwrap().liquid else {
            panic!("{a:?}")
        };
        assert!((l.latent - 8.5e5).abs() < 1e-6);
        assert_eq!(l.tension, OwnLiquid::USUAL.tension);
        // No drop dries in a flow without heat.
        assert!(!keys(&own).contains(&DRIES) && !keys(&own).contains(&CAPACITY));
        own.heat = FlowHeat::Carried;
        assert!(keys(&own).contains(&DRIES));
    }
}
