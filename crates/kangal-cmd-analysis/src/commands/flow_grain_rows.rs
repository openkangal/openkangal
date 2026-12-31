// SPDX-License-Identifier: AGPL-3.0-or-later
//! The settings of a flow for the grains it carries (docs/design/flow-case.md): a switch,
//! and its rows while it is on.

use super::flow_carried_rows::{count, row, within};
use super::flow_spray_rows as sprays;
use crate::analysis::{FlowGrains, Flowing, GrainAtWall, GrainSpread};
use crate::command::{Field, FieldValue};
use crate::i18n::{tr, Lang};
use crate::units::{NumberFormat, Quantity};

const GRAINS: &str = "f_ana_grains";
const DIAMETER: &str = "f_ana_grain_diameter";
const DIFFER: &str = "f_ana_grain_differ";
const EVENNESS: &str = "f_ana_grain_evenness";
const LEAST: &str = "f_ana_grain_smallest";
const MOST: &str = "f_ana_grain_largest";
const DENSITY: &str = "f_ana_grain_density";
const COUNT: &str = "f_ana_grain_count";
const SINKS: &str = "f_ana_grain_sinks";
const EDDIES: &str = "f_ana_grain_eddies";
const AT_WALLS: &str = "f_ana_grain_at_walls";
const SQUARE: &str = "f_ana_grain_square";
const ALONG: &str = "f_ana_grain_along";
const SPLASHES: &str = "f_ana_grain_splashes";
const THROWN: &str = "f_ana_grain_thrown";
const SEED: &str = "f_ana_grain_seed";

pub(super) fn rows(own: &Flowing, out: &mut Vec<Field>) {
    out.push(row(GRAINS, FieldValue::Bool(own.grains.is_some())));
    let Some(g) = own.grains else { return };
    out.extend([
        row(DIAMETER, FieldValue::Number(g.diameter)),
        row(DIFFER, FieldValue::Bool(g.spread.is_some())),
    ]);
    if let Some(s) = g.spread {
        out.extend([
            row(EVENNESS, FieldValue::Number(s.evenness)),
            row(LEAST, FieldValue::Number(s.least)),
            row(MOST, FieldValue::Number(s.most)),
        ]);
    }
    out.extend([
        row(DENSITY, FieldValue::Number(g.density)),
        count(COUNT, g.count, FlowGrains::COUNT),
        row(SINKS, FieldValue::Bool(g.sinks)),
        row(EDDIES, FieldValue::Bool(g.eddies)),
        row(
            AT_WALLS,
            FieldValue::Choice {
                options: GrainAtWall::KEYS,
                selected: g.at_walls.index(),
            },
        ),
    ]);
    if let GrainAtWall::Bounces { square, along } = g.at_walls {
        out.extend([
            row(SQUARE, FieldValue::Number(square)),
            row(ALONG, FieldValue::Number(along)),
        ]);
    }
    if let GrainAtWall::Wets { splashes, thrown } = g.at_walls {
        out.extend([
            row(SPLASHES, FieldValue::Number(splashes)),
            row(THROWN, FieldValue::Number(thrown)),
        ]);
    }
    if g.eddies || g.spread.is_some() {
        out.push(count(SEED, g.seed, FlowGrains::SEED));
    }
    sprays::rows(own, &g, out);
}

/// Puts `value` of row `key` into `own`.
pub(super) fn set(own: &mut Flowing, key: &str, value: FieldValue) {
    if let (GRAINS, FieldValue::Bool(on)) = (key, value) {
        own.grains = on.then_some(FlowGrains::USUAL);
        return;
    }
    let Some(g) = &mut own.grains else { return };
    sprays::set(g, key, value);
    match value {
        FieldValue::Number(v) if v.is_finite() => set_number(g, key, v),
        FieldValue::Bool(on) => match key {
            SINKS => g.sinks = on,
            EDDIES => g.eddies = on,
            DIFFER => g.spread = on.then(|| GrainSpread::about(g.diameter)),
            _ => {}
        },
        FieldValue::Integer { value, .. } => match key {
            COUNT => g.count = within(value, FlowGrains::COUNT),
            SEED => g.seed = within(value, FlowGrains::SEED),
            _ => {}
        },
        FieldValue::Choice { selected, .. } if key == AT_WALLS => {
            g.at_walls = GrainAtWall::of_index(selected);
        }
        _ => {}
    }
}

fn set_number(g: &mut FlowGrains, key: &str, v: f64) {
    match key {
        DIAMETER if v > 0.0 => g.diameter = v,
        DENSITY if v > 0.0 => g.density = v,
        _ => {}
    }
    if let GrainAtWall::Bounces { square, along } = &mut g.at_walls {
        match key {
            SQUARE => *square = v.clamp(0.0, 1.0),
            ALONG => *along = v.clamp(0.0, 1.0),
            _ => {}
        }
    }
    if let GrainAtWall::Wets { splashes, thrown } = &mut g.at_walls {
        match key {
            SPLASHES => *splashes = v.max(0.0),
            THROWN => *thrown = v.clamp(0.0, 1.0),
            _ => {}
        }
    }
    let Some(s) = &mut g.spread else { return };
    match key {
        EVENNESS => {
            let [low, high] = GrainSpread::EVENNESS;
            s.evenness = v.clamp(low, high);
        }
        LEAST if v > 0.0 && v < s.most => s.least = v,
        MOST if v > s.least => s.most = v,
        _ => {}
    }
}

/// In words, for the report.
pub(super) fn said(own: &Flowing, f: &NumberFormat, lang: Lang) -> Vec<(&'static str, String)> {
    let Some(g) = own.grains else {
        return Vec::new();
    };
    let number = |v| f.result_number(Quantity::Real, v);
    let mut out = vec![(DIAMETER, number(g.diameter))];
    if let Some(s) = g.spread {
        out.push((EVENNESS, number(s.evenness)));
        out.push((LEAST, number(s.least)));
        out.push((MOST, number(s.most)));
    }
    out.push((DENSITY, number(g.density)));
    out.push((COUNT, g.count.to_string()));
    if g.eddies {
        out.push((EDDIES, tr(lang, "ana_yes").to_owned()));
    }
    let at = tr(lang, GrainAtWall::KEYS[g.at_walls.index()]);
    out.push((AT_WALLS, at.to_owned()));
    if let GrainAtWall::Bounces { square, along } = g.at_walls {
        out.push((SQUARE, number(square)));
        out.push((ALONG, number(along)));
    }
    if let GrainAtWall::Wets { splashes, thrown } = g.at_walls {
        out.push((SPLASHES, number(splashes)));
        out.push((THROWN, number(thrown)));
    }
    out.extend(sprays::said(&g, f, lang));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(own: &Flowing) -> Vec<&'static str> {
        let mut all = Vec::new();
        rows(own, &mut all);
        all.iter().map(|f| f.key).collect()
    }

    #[test]
    fn a_choice_brings_its_rows() {
        let mut own = Flowing::USUAL;
        assert_eq!(keys(&own), [GRAINS]);
        set(&mut own, GRAINS, FieldValue::Bool(true));
        assert!(keys(&own).contains(&SEED) && !keys(&own).contains(&SQUARE));
        set(&mut own, DIFFER, FieldValue::Bool(true));
        assert!(keys(&own).contains(&EVENNESS));
        let bounces = FieldValue::Choice {
            options: GrainAtWall::KEYS,
            selected: 1,
        };
        set(&mut own, AT_WALLS, bounces);
        assert!(keys(&own).contains(&SQUARE));
        set(&mut own, EDDIES, FieldValue::Bool(false));
        set(&mut own, DIFFER, FieldValue::Bool(false));
        assert!(!keys(&own).contains(&SEED));
    }

    #[test]
    fn the_smallest_stays_below_the_largest() {
        let mut own = Flowing::USUAL;
        set(&mut own, GRAINS, FieldValue::Bool(true));
        set(&mut own, DIFFER, FieldValue::Bool(true));
        let before = own;
        set(&mut own, LEAST, FieldValue::Number(1e6));
        set(&mut own, MOST, FieldValue::Number(1e-6));
        assert_eq!(own, before);
        set(&mut own, SQUARE, FieldValue::Number(0.1));
        assert_eq!(own, before, "they stick");
    }
}
