// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a fatigue case is asked, as rows of its dialog and as lines of the
//! report (docs/design/study-kinds.md, "Fatigue"). The table of a load
//! spectrum or a history is that of `shaking::Table`.

use super::judging_rows as judging;
use super::notch_rows as notch;
use super::shaking::table::thinned;
use super::shaking::DRAWN;
use crate::analysis::{AsMade, Finish, NotchRule, Reached, Repeating, Repeats, StudyKind};
use crate::command::{Axis, Chart, Field, FieldValue, Series};
use crate::i18n::{tr, Lang};
use crate::units::{NumberFormat, Quantity};

const COMES: &str = "f_ana_load_comes";
const RATIO: &str = "f_ana_load_ratio";
const WANTED: &str = "f_ana_wanted_life";
const BY_STRAIN: &str = "f_ana_by_strain";
const FINISH: &str = "f_ana_finish";
const ROUGH: &str = "f_ana_rough_depth";
pub(super) const SIZE: &str = "f_ana_bent_size";
const REACHED: &str = "f_ana_reached";
const FACTOR: &str = "f_ana_own_factor";

/// The text key of the table of `kind`, when its loads come by one.
pub(super) fn table_key(kind: StudyKind) -> Option<&'static str> {
    match kind {
        StudyKind::Fatigue(r) => match r.comes {
            Repeats::Levels(_) => Some("f_ana_table_levels"),
            Repeats::History => Some("f_ana_table_history"),
            _ => None,
        },
        _ => None,
    }
}

pub(super) fn rows(r: Repeating) -> Vec<Field> {
    let row = |key, value| Field { key, value };
    let choice = |options, selected| FieldValue::Choice { options, selected };
    let mut out = vec![row(COMES, choice(Repeats::KEYS, r.comes.index()))];
    if let Some(ratio) = r.comes.ratio() {
        out.push(row(RATIO, FieldValue::Number(ratio)));
    }
    notch::push_loading(r, &mut out);
    out.push(row(WANTED, FieldValue::Number(r.wanted)));
    out.push(row(BY_STRAIN, FieldValue::Bool(r.by_strain)));
    out.push(row(FINISH, choice(Finish::KEYS, r.made.finish.index())));
    if let Finish::Rough(rz) = r.made.finish {
        out.push(row(ROUGH, FieldValue::Number(rz)));
    }
    notch::push_notch(r, &mut out);
    // A rule for notches counts the fall below the skin itself.
    if r.notch == NotchRule::Peak {
        out.push(row(SIZE, FieldValue::Number(r.made.size.unwrap_or(0.0))));
    }
    out.push(row(REACHED, choice(Reached::KEYS, r.made.reached.index())));
    out.push(row(
        FACTOR,
        FieldValue::Number(r.made.factor.unwrap_or(1.0)),
    ));
    judging::push_rows(r, &mut out);
    out
}

pub(super) fn set(r: &mut Repeating, key: &str, value: FieldValue) {
    if !notch::set(r, key, value) {
        set_own(r, key, value);
    }
    *r = r.fitting();
}

fn set_own(r: &mut Repeating, key: &str, value: FieldValue) {
    match (key, value) {
        (COMES, FieldValue::Choice { selected, .. }) if selected != r.comes.index() => {
            r.comes = Repeats::of_index(selected);
        }
        (RATIO, FieldValue::Number(v)) if v.is_finite() && v < 1.0 => {
            if let Some(own) = r.comes.ratio_mut() {
                *own = v;
            }
        }
        (WANTED, FieldValue::Number(v)) if v.is_finite() && v >= 1.0 => r.wanted = v,
        (BY_STRAIN, FieldValue::Bool(on)) => {
            r.by_strain = on;
        }
        (FINISH, FieldValue::Choice { selected, .. }) if selected != r.made.finish.index() => {
            r.made.finish = Finish::of_index(selected);
        }
        (ROUGH, FieldValue::Number(v)) if v.is_finite() && v > 0.0 => {
            if let Finish::Rough(own) = &mut r.made.finish {
                *own = v;
            }
        }
        (SIZE, FieldValue::Number(v)) if (0.0..=AsMade::LARGEST).contains(&v) => {
            r.made.size = (v > 0.0).then_some(v);
        }
        (REACHED, FieldValue::Choice { selected, .. }) => {
            let chosen = Reached::ALL.get(selected);
            r.made.reached = chosen.copied().unwrap_or(r.made.reached);
        }
        (FACTOR, FieldValue::Number(v)) if v > 0.0 && v <= AsMade::MOST => {
            r.made.factor = (v != 1.0).then_some(v);
        }
        (key, value) => judging::set(r, key, value),
    }
}

/// The settings in words: the text key of each, and its value.
pub(super) fn said(r: Repeating, f: &NumberFormat, lang: Lang) -> Vec<(&'static str, String)> {
    let number = |v| f.result_number(Quantity::Real, v);
    let word = |keys: &[&'static str], i: usize| tr(lang, keys[i]).to_owned();
    let mut out = vec![
        (COMES, word(Repeats::KEYS, r.comes.index())),
        (WANTED, number(r.wanted)),
    ];
    if let Some(ratio) = r.comes.ratio() {
        out.push((RATIO, number(ratio)));
    }
    let finish = word(Finish::KEYS, r.made.finish.index());
    out.push((
        FINISH,
        match r.made.finish {
            Finish::Rough(rz) => format!("{finish}: {} \u{b5}m", number(rz)),
            _ => finish,
        },
    ));
    if let Some(size) = r.made.size {
        out.push((SIZE, f.result(Quantity::Length, size)));
    }
    out.push((REACHED, word(Reached::KEYS, r.made.reached.index())));
    if let Some(factor) = r.made.factor {
        out.push((FACTOR, number(factor)));
    }
    out.extend(notch::said(r, f, lang));
    out.extend(judging::said(r, f, lang));
    out
}

/// The table as a diagram: a history over time, or how many cycles are at
/// least so large.
pub(super) fn chart(kind: StudyKind, curve: &[[f64; 2]], lang: Lang) -> Chart {
    let levels = matches!(kind, StudyKind::Fatigue(r) if r.comes.ratio().is_some());
    let axis = |key, logarithmic| Axis {
        title: tr(lang, key).to_owned(),
        logarithmic,
    };
    let (x, points) = match levels {
        true => (axis("ana_axis_cycles", true), exceeded(curve)),
        false => (axis("ana_axis_time", false), thinned(curve, DRAWN)),
    };
    Chart {
        x,
        y: axis("ana_axis_times", false),
        series: vec![Series {
            name: String::new(),
            points,
        }],
    }
}

/// The steps of a load spectrum: `[cycles, size]`, the largest size first,
/// each over the cycles that reach it.
fn exceeded(levels: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let mut sorted = levels.to_vec();
    sorted.sort_by(|a, b| b[0].total_cmp(&a[0]));
    let mut before = 0.0;
    let mut out = Vec::with_capacity(2 * sorted.len());
    for [size, cycles] in sorted {
        // One cycle is where a logarithmic axis starts.
        out.push([f64::max(before, 1.0), size]);
        before += cycles;
        out.push([f64::max(before, 1.0), size]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_spectrum_is_drawn_from_its_largest_cycle_on() {
        let steps = exceeded(&[[0.5, 990.0], [1.0, 10.0]]);
        assert_eq!(steps, [[1.0, 1.0], [10.0, 1.0], [10.0, 0.5], [1000.0, 0.5]]);
    }

    #[test]
    fn rows_come_with_what_they_belong_to() {
        let mut r = Repeating::USUAL;
        let has = |r: Repeating, key: &str| rows(r).iter().any(|f| f.key == key);
        assert!(!has(r, RATIO) && !has(r, ROUGH));
        let pick = |options, selected| FieldValue::Choice { options, selected };
        set(&mut r, COMES, pick(Repeats::KEYS, 3));
        set(&mut r, FINISH, pick(Finish::KEYS, 5));
        assert!(has(r, RATIO) && has(r, ROUGH));
        set(&mut r, ROUGH, FieldValue::Number(25.0));
        assert_eq!(r.made.finish, Finish::Rough(25.0));
        set(&mut r, SIZE, FieldValue::Number(40.0));
        set(&mut r, SIZE, FieldValue::Number(400.0));
        assert_eq!(r.made.size, Some(40.0));
        set(&mut r, SIZE, FieldValue::Number(0.0));
        assert_eq!(r.made.size, None);
        set(&mut r, FACTOR, FieldValue::Number(1.2));
        set(&mut r, FACTOR, FieldValue::Number(0.0));
        assert_eq!(r.made.factor, Some(1.2));
        set(&mut r, FACTOR, FieldValue::Number(1.0));
        assert_eq!(r.made.factor, None);
        assert_eq!(table_key(StudyKind::Fatigue(r)), Some("f_ana_table_levels"));
    }
}
