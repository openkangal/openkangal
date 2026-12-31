// SPDX-License-Identifier: AGPL-3.0-or-later
//! By which rules a fatigue case counts, as rows of its dialog and as lines
//! of the report (docs/design/study-kinds.md, "Fatigue"). A rule without an
//! effect beside the others has no row.

use crate::analysis::{BelowCurve, CountedStress, MeanRule, Repeating, Reserve, StrainMeanRule};
use crate::command::{Field, FieldValue};
use crate::i18n::{tr, Lang};
use crate::units::{NumberFormat, Quantity};

const STRESS: &str = "f_ana_counts";
/// Along X, Y and Z.
const ALONG: [&str; 3] = ["f_ana_counts_x", "f_ana_counts_y", "f_ana_counts_z"];
const SHARE: &str = "f_ana_counts_share";
const MEAN: &str = "f_ana_mean_rule";
const MEAN_NUMBER: &str = "f_ana_mean_number";
const STRAIN_MEAN: &str = "f_ana_strain_mean";
const BELOW: &str = "f_ana_below_curve";
const RESERVE: &str = "f_ana_reserve";

/// The stresses that can be counted: by local strains not the shear of a
/// plane, the last one.
fn stresses(r: &Repeating) -> &'static [&'static str] {
    let all = CountedStress::KEYS;
    &all[..all.len() - usize::from(r.by_strain)]
}

/// Does the shear of a plane bring its own mean stress?
fn by_shear(r: &Repeating) -> bool {
    matches!(r.judged.stress, CountedStress::PlaneByShear(_))
}

pub(super) fn push_rows(r: Repeating, out: &mut Vec<Field>) {
    let rules = r.judged;
    let mut row = |key, value| out.push(Field { key, value });
    let choice = |options, selected| FieldValue::Choice { options, selected };
    row(STRESS, choice(stresses(&r), rules.stress.index()));
    match rules.stress {
        CountedStress::Direction(d) => {
            for (key, v) in ALONG.into_iter().zip(d) {
                row(key, FieldValue::Number(v));
            }
        }
        CountedStress::PlaneByShear(k) => row(SHARE, FieldValue::Number(k)),
        _ => {}
    }
    if r.by_strain {
        let own = rules.strain_mean.index();
        row(STRAIN_MEAN, choice(StrainMeanRule::KEYS, own));
        return;
    }
    if !by_shear(&r) {
        row(MEAN, choice(MeanRule::KEYS, rules.mean.index()));
        if let Some(v) = rules.mean.number() {
            row(MEAN_NUMBER, FieldValue::Number(v));
        }
    }
    row(BELOW, choice(BelowCurve::KEYS, rules.below.index()));
    if !by_shear(&r) {
        row(RESERVE, choice(Reserve::KEYS, rules.reserve.index()));
    }
}

pub(super) fn set(r: &mut Repeating, key: &str, value: FieldValue) {
    let rules = &mut r.judged;
    match (key, value) {
        (STRESS, FieldValue::Choice { selected, .. }) if selected != rules.stress.index() => {
            rules.stress = CountedStress::of_index(selected);
        }
        (SHARE, FieldValue::Number(v)) if (0.0..=2.0).contains(&v) => {
            if let CountedStress::PlaneByShear(own) = &mut rules.stress {
                *own = v;
            }
        }
        (MEAN, FieldValue::Choice { selected, .. }) if selected != rules.mean.index() => {
            rules.mean = MeanRule::of_index(selected);
        }
        (MEAN_NUMBER, FieldValue::Number(v)) => {
            rules.mean = rules.mean.with_number(v).unwrap_or(rules.mean);
        }
        (STRAIN_MEAN, FieldValue::Choice { selected, .. }) => {
            let chosen = StrainMeanRule::ALL.get(selected);
            rules.strain_mean = chosen.copied().unwrap_or(rules.strain_mean);
        }
        (BELOW, FieldValue::Choice { selected, .. }) => {
            let chosen = BelowCurve::ALL.get(selected);
            rules.below = chosen.copied().unwrap_or(rules.below);
        }
        (RESERVE, FieldValue::Choice { selected, .. }) => {
            let chosen = Reserve::ALL.get(selected);
            rules.reserve = chosen.copied().unwrap_or(rules.reserve);
        }
        (key, FieldValue::Number(v)) if v.is_finite() => {
            let axis = ALONG.iter().position(|own| *own == key);
            if let (Some(i), CountedStress::Direction(d)) = (axis, &mut rules.stress) {
                let mut next = *d;
                next[i] = v;
                // Without any length it points nowhere.
                if next.iter().any(|v| v.abs() > 1e-9) {
                    *d = next;
                }
            }
        }
        _ => {}
    }
    *rules = rules.fitting(r.by_strain);
}

/// The rules in words: the text key of each that counts, and its value.
pub(super) fn said(r: Repeating, f: &NumberFormat, lang: Lang) -> Vec<(&'static str, String)> {
    let rules = r.judged;
    let number = |v| f.result_number(Quantity::Real, v);
    let word = |keys: &[&'static str], i: usize| tr(lang, keys[i]).to_owned();
    let stress = word(CountedStress::KEYS, rules.stress.index());
    let mut out = vec![(
        STRESS,
        match rules.stress {
            CountedStress::Direction(d) => {
                format!("{stress}: {}", d.map(number).join(", "))
            }
            CountedStress::PlaneByShear(k) => format!("{stress}: {}", number(k)),
            _ => stress,
        },
    )];
    if r.by_strain {
        let own = rules.strain_mean.index();
        out.push((STRAIN_MEAN, word(StrainMeanRule::KEYS, own)));
        return out;
    }
    if !by_shear(&r) {
        let mean = word(MeanRule::KEYS, rules.mean.index());
        let mean = match rules.mean.number() {
            Some(v) => format!("{mean}: {}", number(v)),
            None => mean,
        };
        out.push((MEAN, mean));
    }
    out.push((BELOW, word(BelowCurve::KEYS, rules.below.index())));
    if !by_shear(&r) {
        out.push((RESERVE, word(Reserve::KEYS, rules.reserve.index())));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn has(r: Repeating, key: &str) -> bool {
        let mut rows = Vec::new();
        push_rows(r, &mut rows);
        rows.iter().any(|f| f.key == key)
    }

    fn pick(r: &mut Repeating, key: &str, selected: usize) {
        let options = CountedStress::KEYS;
        set(r, key, FieldValue::Choice { options, selected });
    }

    #[test]
    fn a_rule_without_an_effect_has_no_row_and_is_not_kept() {
        let mut r = Repeating::USUAL;
        pick(&mut r, MEAN, 4);
        pick(&mut r, RESERVE, 1);
        assert_eq!(r.judged.mean, MeanRule::Gerber);
        pick(&mut r, STRESS, 5);
        assert!(has(r, SHARE) && has(r, BELOW) && !has(r, MEAN) && !has(r, RESERVE));
        assert_eq!(r.judged.mean, MeanRule::Proposed);
        assert_eq!(r.judged.reserve, Reserve::Loads);
        r.by_strain = true;
        r.judged = r.judged.fitting(true);
        assert!(has(r, STRAIN_MEAN) && !has(r, BELOW) && !has(r, SHARE));
        assert_eq!(stresses(&r).len(), CountedStress::KEYS.len() - 1);
    }

    #[test]
    fn numbers_stay_within_what_their_rule_can_be() {
        let mut r = Repeating::USUAL;
        pick(&mut r, MEAN, 7);
        set(&mut r, MEAN_NUMBER, FieldValue::Number(0.2));
        set(&mut r, MEAN_NUMBER, FieldValue::Number(1.5));
        assert_eq!(r.judged.mean, MeanRule::Sensitivity(0.2));
        pick(&mut r, STRESS, 3);
        set(&mut r, ALONG[0], FieldValue::Number(0.0));
        assert_eq!(r.judged.stress, CountedStress::Direction([1.0, 0.0, 0.0]));
        set(&mut r, ALONG[2], FieldValue::Number(1.0));
        set(&mut r, ALONG[0], FieldValue::Number(0.0));
        assert_eq!(r.judged.stress, CountedStress::Direction([0.0, 0.0, 1.0]));
    }
}
