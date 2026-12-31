// SPDX-License-Identifier: AGPL-3.0-or-later
//! The settings of a nonlinear case as rows of its dialog and in words
//! (docs/design/nonlinear-case.md).

use crate::analysis::{Bent, DrawnLoaded, Falling, Loading, Way};
use crate::command::{Field, FieldValue};
use crate::i18n::{tr, Lang};
use crate::units::{NumberFormat, Quantity};

const YIELDS: &str = "f_ana_yields";
const LARGE: &str = "f_ana_large";
const WAY: &str = "f_ana_way";
const TIMES: &str = "f_ana_times";
const STATES: &str = "f_ana_states_kept";
const CREEPS: &str = "f_ana_creeps";
const HOURS: &str = "f_ana_creep_hours";
const BEYOND: &str = "f_ana_beyond_largest";
const DOWN_TO: &str = "f_ana_down_to";
const STEP: &str = "f_ana_largest_step";
const BENT: &str = "f_ana_bent";
const SHAPE: &str = "f_ana_bent_shape";
const BY: &str = "f_ana_bent_by";
const DAMPED: &str = "f_ana_damped";
const ITSELF: &str = "f_ana_itself";
const ITS_FRICTION: &str = "f_ana_itself_friction";
const EASED: &str = "f_ana_eased";
const DRAWN: &str = "f_ana_drawn_loaded";
const WITHIN: &str = "f_ana_drawn_within";
const ROUNDS: &str = "f_ana_drawn_rounds";
const PUTS_RIGHT: &str = "f_ana_puts_right";

/// The hours the load stands when nothing else is said.
const USUAL_HOURS: f64 = 1000.0;
/// How far a part is bent before any load when nothing else is said, mm.
const USUAL_BEND: f64 = 0.1;

pub(super) fn quantity_of(key: &str) -> Option<Quantity> {
    matches!(key, STEP | BY | WITHIN).then_some(Quantity::Length)
}

pub(super) fn rows(l: Loading) -> Vec<Field> {
    let row = |key, value| Field { key, value };
    let way = FieldValue::Choice {
        options: Way::KEYS,
        selected: Way::ALL.iter().position(|w| *w == l.way).unwrap_or(0),
    };
    let [min, max] = Loading::KEPT.map(i64::from);
    let value = l.kept.into();
    let mut out = vec![
        row(YIELDS, FieldValue::Bool(l.yields)),
        row(LARGE, FieldValue::Bool(l.large)),
        row(WAY, way),
    ];
    // How far, how often and how long is then said step by step.
    let steps = l.way == Way::Steps;
    if steps {
        out.push(row("f_ana_note", FieldValue::Info("ana_note_load_steps")));
    } else {
        out.push(row(TIMES, FieldValue::Number(l.times)));
        out.push(row(STATES, FieldValue::Integer { value, min, max }));
    }
    // A load that is looked for neither stands nor comes off.
    if l.beyond.is_none() && !steps {
        out.push(row(CREEPS, FieldValue::Bool(l.hours > 0.0)));
        if l.hours > 0.0 {
            out.push(row(HOURS, FieldValue::Number(l.hours)));
        }
    }
    if l.way == Way::Up && l.hours == 0.0 && l.drawn.is_none() {
        out.push(row(BEYOND, FieldValue::Bool(l.beyond.is_some())));
        if let Some(b) = l.beyond {
            out.push(row(DOWN_TO, FieldValue::Number(100.0 * b.down_to)));
            out.push(row(STEP, FieldValue::Number(b.step)));
        }
    }
    if l.beyond.is_none() && l.hours == 0.0 {
        out.push(row(DAMPED, FieldValue::Bool(l.damped)));
    }
    // Parts of a body come together by large motions only.
    if l.large {
        out.push(row(ITSELF, FieldValue::Bool(l.itself.is_some())));
        if let Some(f) = l.itself {
            out.push(row(ITS_FRICTION, FieldValue::Number(f)));
        }
    }
    if l.may_put_right() {
        out.push(row(PUTS_RIGHT, FieldValue::Bool(l.puts_right)));
    }
    out.push(row(EASED, FieldValue::Bool(l.eased)));
    if l.can_be_drawn_loaded() {
        out.push(row(DRAWN, FieldValue::Bool(l.drawn.is_some())));
    }
    if let Some(d) = l.drawn {
        let [min, max] = DrawnLoaded::ROUNDS.map(i64::from);
        let value = d.rounds.into();
        out.push(row(WITHIN, FieldValue::Number(d.within)));
        out.push(row(ROUNDS, FieldValue::Integer { value, min, max }));
        // It begins at the shape that is looked for, and no other.
        return out;
    }
    out.push(row(BENT, FieldValue::Bool(l.bent.is_some())));
    if let Some(b) = l.bent {
        let (value, min, max) = (b.shape.into(), 1, Bent::MOST.into());
        out.push(row(SHAPE, FieldValue::Integer { value, min, max }));
        out.push(row(BY, FieldValue::Number(b.by)));
    }
    out
}

pub(super) fn set(l: &mut Loading, key: &str, value: FieldValue) {
    set_one(l, key, value);
    // What it cannot go beside switches it off.
    l.puts_right &= l.may_put_right();
}

fn set_one(l: &mut Loading, key: &str, value: FieldValue) {
    match value {
        FieldValue::Bool(on) => switch(l, key, on),
        FieldValue::Number(v) if v.is_finite() => set_number(l, key, v),
        FieldValue::Choice { selected, .. } if key == WAY => {
            l.way = Way::ALL.get(selected).copied().unwrap_or(l.way);
            if l.way != Way::Up {
                l.beyond = None;
            }
            if l.way == Way::Steps {
                l.go_by_steps();
            }
            l.drawn = l.drawn.filter(|_| l.can_be_drawn_loaded());
        }
        FieldValue::Integer { value, .. } if key == STATES => {
            let [least, most] = Loading::KEPT.map(i64::from);
            l.kept = value.clamp(least, most) as u32;
        }
        FieldValue::Integer { value, .. } if key == ROUNDS => {
            let [least, most] = DrawnLoaded::ROUNDS.map(i64::from);
            if let Some(d) = &mut l.drawn {
                d.rounds = value.clamp(least, most) as u32;
            }
        }
        FieldValue::Integer { value, .. } if key == SHAPE => {
            if let Some(b) = &mut l.bent {
                b.shape = value.clamp(1, Bent::MOST.into()) as u32;
            }
        }
        _ => {}
    }
}

fn switch(l: &mut Loading, key: &str, on: bool) {
    match key {
        YIELDS => l.yields = on,
        LARGE => {
            l.large = on;
            l.itself = l.itself.filter(|_| on);
        }
        ITSELF => l.itself = (on && l.large).then_some(0.0),
        EASED => l.eased = on,
        DRAWN => l.drawn = (on && l.can_be_drawn_loaded()).then_some(DrawnLoaded::USUAL),
        PUTS_RIGHT => l.puts_right = on,
        CREEPS => {
            l.hours = if on { USUAL_HOURS } else { 0.0 };
            l.damped &= !on;
        }
        BEYOND => {
            l.beyond = (on && l.drawn.is_none()).then_some(Falling::USUAL);
            l.damped &= !on;
        }
        DAMPED => l.damped = on && l.beyond.is_none() && l.hours == 0.0,
        BENT => {
            l.bent = (on && l.drawn.is_none()).then_some(Bent {
                shape: 1,
                by: USUAL_BEND,
            });
        }
        _ => {}
    }
}

fn set_number(l: &mut Loading, key: &str, v: f64) {
    match (key, &mut l.beyond, &mut l.bent) {
        (TIMES, ..) if v > 0.0 => l.times = v,
        (HOURS, ..) if v > 0.0 => l.hours = v,
        (WITHIN, ..) if v >= 0.0 => {
            l.drawn = l.drawn.map(|d| DrawnLoaded { within: v, ..d });
        }
        (ITS_FRICTION, ..) if v >= 0.0 => l.itself = l.itself.map(|_| v),
        (DOWN_TO, Some(b), _) if (0.0..=95.0).contains(&v) => b.down_to = v / 100.0,
        (STEP, Some(b), _) if v >= 0.0 => b.step = v,
        (BY, _, Some(b)) if v > 0.0 => b.by = v,
        _ => {}
    }
}

/// The settings in words: the text key of each, and its value.
pub(super) fn said(l: Loading, f: &NumberFormat, lang: Lang) -> Vec<(&'static str, String)> {
    let yes = |on| tr(lang, if on { "ana_yes" } else { "ana_no" }).to_owned();
    let number = |v| f.result_number(Quantity::Real, v);
    let way = Way::ALL.iter().position(|w| *w == l.way).unwrap_or(0);
    let mut out = vec![
        (YIELDS, yes(l.yields)),
        (LARGE, yes(l.large)),
        (WAY, tr(lang, Way::KEYS[way]).to_owned()),
    ];
    if l.way != Way::Steps {
        out.push((TIMES, number(l.times)));
    }
    if l.damped {
        out.push((DAMPED, yes(true)));
    }
    if let Some(f) = l.itself {
        out.push((ITSELF, yes(true)));
        out.push((ITS_FRICTION, number(f)));
    }
    if l.eased {
        out.push((EASED, yes(true)));
    }
    if l.puts_right {
        out.push((PUTS_RIGHT, yes(true)));
    }
    if l.hours > 0.0 {
        out.push((HOURS, number(l.hours)));
    }
    if let Some(b) = l.beyond {
        out.push((DOWN_TO, number(100.0 * b.down_to)));
    }
    if let Some(d) = l.drawn {
        out.push((DRAWN, yes(true)));
        if d.within > 0.0 {
            out.push((WITHIN, f.result(Quantity::Length, d.within)));
        }
    }
    if let Some(b) = l.bent {
        out.push((SHAPE, b.shape.to_string()));
        out.push((BY, f.result(Quantity::Length, b.by)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(l: Loading) -> Vec<&'static str> {
        rows(l).into_iter().map(|f| f.key).collect()
    }

    #[test]
    fn a_body_touches_itself_only_when_it_moves_far() {
        let mut l = Loading::USUAL;
        assert!(!keys(l).contains(&ITSELF));
        set(&mut l, ITSELF, FieldValue::Bool(true));
        assert_eq!(l.itself, None);
        set(&mut l, LARGE, FieldValue::Bool(true));
        set(&mut l, ITSELF, FieldValue::Bool(true));
        set(&mut l, ITS_FRICTION, FieldValue::Number(0.2));
        assert_eq!(l.itself, Some(0.2));
        set(&mut l, LARGE, FieldValue::Bool(false));
        assert_eq!(l.itself, None);
    }

    #[test]
    fn a_part_drawn_under_load_begins_at_no_other_shape() {
        let mut l = Loading::USUAL;
        set(&mut l, DRAWN, FieldValue::Bool(true));
        set(&mut l, WITHIN, FieldValue::Number(0.01));
        assert_eq!(l.drawn.unwrap().within, 0.01);
        assert!(!keys(l).contains(&BENT) && !keys(l).contains(&BEYOND));
        set(&mut l, BENT, FieldValue::Bool(true));
        assert_eq!(l.bent, None);
        let (options, selected) = (Way::KEYS, 1);
        set(&mut l, WAY, FieldValue::Choice { options, selected });
        assert!(l.drawn.is_none() && !keys(l).contains(&DRAWN));
    }

    #[test]
    fn elements_are_put_right_only_when_it_moves_far() {
        let mut l = Loading::USUAL;
        assert!(!keys(l).contains(&PUTS_RIGHT));
        set(&mut l, PUTS_RIGHT, FieldValue::Bool(true));
        assert!(!l.puts_right);
        set(&mut l, LARGE, FieldValue::Bool(true));
        set(&mut l, PUTS_RIGHT, FieldValue::Bool(true));
        assert!(l.puts_right && keys(l).contains(&PUTS_RIGHT));
        set(&mut l, DAMPED, FieldValue::Bool(true));
        assert!(!l.puts_right && !keys(l).contains(&PUTS_RIGHT));
    }

    #[test]
    fn what_excludes_each_other_is_not_offered_together() {
        let mut l = Loading::USUAL;
        assert!(keys(l).contains(&CREEPS) && keys(l).contains(&BEYOND));
        set(&mut l, BEYOND, FieldValue::Bool(true));
        assert!(keys(l).contains(&DOWN_TO) && !keys(l).contains(&CREEPS));
        let (options, selected) = (Way::KEYS, 1);
        set(&mut l, WAY, FieldValue::Choice { options, selected });
        assert_eq!(l.beyond, None);
        set(&mut l, CREEPS, FieldValue::Bool(true));
        set(&mut l, HOURS, FieldValue::Number(50.0));
        assert_eq!(l.hours, 50.0);
        assert!(!keys(l).contains(&BEYOND));
        assert!(!keys(l).contains(&DAMPED), "both read the time");
        set(&mut l, CREEPS, FieldValue::Bool(false));
        set(&mut l, DAMPED, FieldValue::Bool(true));
        let (options, selected) = (Way::KEYS, 3);
        set(&mut l, WAY, FieldValue::Choice { options, selected });
        assert!(l.damped && keys(l).contains(&DAMPED));
        assert!(!keys(l).contains(&TIMES) && !keys(l).contains(&CREEPS));
        set(&mut l, BENT, FieldValue::Bool(true));
        set(&mut l, BY, FieldValue::Number(-1.0));
        assert_eq!(l.bent.unwrap().by, USUAL_BEND, "it stays");
    }
}
