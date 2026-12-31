// SPDX-License-Identifier: AGPL-3.0-or-later
//! The settings of a drop and an impact as rows of the dialog and as lines
//! of the report (docs/design/impact-cases.md).

use super::thrown;
use crate::analysis::{Blow, FrictionOfSliding, StudyKind, Toward};
use crate::command::{Field, FieldValue};
use crate::i18n::{tr, Lang};
use crate::units::{NumberFormat, Quantity};

const HEIGHT: &str = "f_ana_fall_height";
const SPEED: &str = "f_ana_hit_speed";
const TOWARD: &str = "f_ana_toward";
const ALONG: [&str; 3] = ["f_ana_along_x", "f_ana_along_y", "f_ana_along_z"];
const TURNS: &str = "f_ana_blow_turns";
const ABOUT: &str = "f_ana_blow_about";
const FRICTION: &str = "f_ana_blow_friction";
const SLIDING: &str = "f_ana_blow_sliding";
const MOVING: &str = "f_ana_blow_moving";
const FALLS: &str = "f_ana_blow_falls";
const ITSELF: &str = "f_ana_blow_itself";
const ADDED: &str = "f_ana_blow_added";
const FILTER: &str = "f_ana_blow_filter";
const SLANTED: &str = "f_ana_floor_slanted";
const FLOOR: [&str; 3] = ["f_ana_floor_x", "f_ana_floor_y", "f_ana_floor_z"];
/// By [`Blow::CLASSES`].
const CLASSES: &[&str] = &[
    "ana_class_none",
    "ana_class_60",
    "ana_class_180",
    "ana_class_600",
    "ana_class_1000",
];
const YIELDS: &str = "f_ana_yields";
const BREAKS_AT: &str = "f_ana_breaks_at";
const BREAKS_PULL: &str = "f_ana_breaks_pull";
const BREAKS_STEP: &str = "f_ana_breaks_step";
const FOLLOW: &str = "f_ana_follow";
const KEPT: &str = "f_ana_blow_kept";

/// The ways to choose from: the axes, and one that is typed.
pub(super) const WAYS: &[&str] = &[
    "ana_toward_x",
    "ana_toward_y",
    "ana_toward_z",
    "ana_toward_neg_x",
    "ana_toward_neg_y",
    "ana_toward_neg_z",
    "ana_toward_own",
];

/// What the number of row `key` measures.
pub(super) fn quantity_of(key: &str) -> Option<Quantity> {
    match key {
        TURNS => Some(Quantity::AngularVelocity),
        BREAKS_PULL => Some(Quantity::Pressure),
        key => thrown::quantity_of(key),
    }
}

pub(super) fn rows(kind: StudyKind, own: Blow) -> Vec<Field> {
    let row = |key, value| Field { key, value };
    let mut out = Vec::new();
    match kind {
        StudyKind::Drop(f) => out.push(row(HEIGHT, FieldValue::Length(f.height))),
        StudyKind::Impact(h) => {
            thrown::push_rows(h.thrown, &mut out);
            if h.thrown.is_none() {
                out.push(row(SPEED, FieldValue::Number(h.speed)));
            }
        }
        _ => {}
    }
    if !thrown::is(kind) {
        push_way(own, &mut out);
    }
    if let StudyKind::Drop(f) = kind {
        out.push(row(SLANTED, FieldValue::Bool(f.floor.is_some())));
        let normal = f.floor.into_iter().flatten().zip(FLOOR);
        out.extend(normal.map(|(v, key)| row(key, FieldValue::Number(v))));
    }
    let [min, max] = Blow::KEPT.map(i64::from);
    let value = own.kept.into();
    out.push(row(FRICTION, FieldValue::Number(own.friction)));
    if own.friction > 0.0 {
        out.push(row(SLIDING, FieldValue::Bool(own.sliding.is_some())));
        if let Some(s) = own.sliding {
            out.push(row(MOVING, FieldValue::Number(s.friction)));
            out.push(row(FALLS, FieldValue::Number(s.falls)));
        }
    }
    out.extend([
        row(ITSELF, FieldValue::Bool(own.itself)),
        row(YIELDS, FieldValue::Bool(own.yields)),
        row(BREAKS_AT, FieldValue::Number(100.0 * own.breaks_at)),
        row(BREAKS_PULL, FieldValue::Number(own.breaks_pull)),
        row(BREAKS_STEP, FieldValue::Number(100.0 * own.breaks_step)),
        row(FOLLOW, FieldValue::Number(own.follow)),
        row(KEPT, FieldValue::Integer { value, min, max }),
        row(
            FILTER,
            FieldValue::Choice {
                options: CLASSES,
                selected: class_of(own),
            },
        ),
        row(ADDED, FieldValue::Number(100.0 * own.added)),
    ]);
    out
}

fn class_of(own: Blow) -> usize {
    let at = Blow::CLASSES.iter().position(|c| *c == own.filter);
    at.unwrap_or(0)
}

/// The way it goes, and how it turns.
fn push_way(own: Blow, out: &mut Vec<Field>) {
    let row = |key, value| Field { key, value };
    let toward = FieldValue::Choice {
        options: WAYS,
        selected: match own.along {
            Some(_) => WAYS.len() - 1,
            None => own.toward.index(),
        },
    };
    out.push(row(TOWARD, toward));
    let along = own.along.into_iter().flatten().zip(ALONG);
    out.extend(along.map(|(v, key)| row(key, FieldValue::Number(v))));
    out.push(row(TURNS, FieldValue::Number(own.turns)));
    if own.turns != 0.0 {
        let options = Toward::KEYS;
        let selected = own.about.index();
        out.push(row(ABOUT, FieldValue::Choice { options, selected }));
    }
}

/// Puts `value` of row `key` into `kind`, when it is a drop or an impact.
pub(super) fn set(kind: &mut StudyKind, key: &str, value: FieldValue) {
    if let StudyKind::Impact(h) = kind {
        if thrown::set(&mut h.thrown, key, value) {
            return;
        }
    }
    match (&mut *kind, key, value) {
        (StudyKind::Drop(f), HEIGHT, FieldValue::Length(v)) if v > 0.0 && v.is_finite() => {
            f.height = v;
        }
        // It starts straight against the fall.
        (StudyKind::Drop(f), SLANTED, FieldValue::Bool(on)) => {
            f.floor = on.then(|| f.blow.direction().map(|v| 0.0 - v));
        }
        (StudyKind::Drop(f), key, FieldValue::Number(v)) if v.is_finite() => {
            let part = FLOOR.iter().zip(f.floor.iter_mut().flatten());
            part.filter(|(k, _)| **k == key)
                .for_each(|(_, own)| *own = v);
        }
        (StudyKind::Impact(h), SPEED, FieldValue::Number(v)) if v > 0.0 && v.is_finite() => {
            h.speed = v;
        }
        _ => {}
    }
    let Some(own) = kind.blow_mut() else { return };
    match (key, value) {
        (TOWARD, FieldValue::Choice { selected, .. }) => {
            // The typed way starts as the axis chosen before.
            let now = own.direction();
            let axis = Toward::ALL.get(selected).copied();
            own.toward = axis.unwrap_or(own.toward);
            own.along = axis.is_none().then_some(now);
        }
        (ABOUT, FieldValue::Choice { selected, .. }) => {
            own.about = Toward::ALL.get(selected).copied().unwrap_or(own.about);
        }
        (TURNS, FieldValue::Number(v)) if v.is_finite() => own.turns = v,
        (key, FieldValue::Number(v)) if v.is_finite() && ALONG.contains(&key) => {
            let part = ALONG.iter().zip(own.along.iter_mut().flatten());
            part.filter(|(k, _)| **k == key)
                .for_each(|(_, own)| *own = v);
        }
        (YIELDS, FieldValue::Bool(on)) => own.yields = on,
        (ITSELF, FieldValue::Bool(on)) => own.itself = on,
        (FILTER, FieldValue::Choice { selected, .. }) => {
            own.filter = Blow::CLASSES.get(selected).copied().unwrap_or(own.filter);
        }
        (SLIDING, FieldValue::Bool(on)) => {
            own.sliding = (on && own.friction > 0.0).then_some(FrictionOfSliding {
                friction: own.friction,
                falls: 0.0,
            });
        }
        (KEPT, FieldValue::Integer { value, .. }) => {
            let [least, most] = Blow::KEPT.map(i64::from);
            own.kept = value.clamp(least, most) as u32;
        }
        (key, FieldValue::Number(v)) if v >= 0.0 && v.is_finite() => match key {
            FRICTION => {
                own.friction = v;
                own.sliding = own.sliding.filter(|_| v > 0.0);
                if let Some(s) = &mut own.sliding {
                    s.friction = s.friction.min(v);
                }
            }
            MOVING => {
                let most = own.friction;
                if let Some(s) = &mut own.sliding {
                    s.friction = v.min(most);
                }
            }
            FALLS => {
                if let Some(s) = &mut own.sliding {
                    s.falls = v;
                }
            }
            BREAKS_AT => own.breaks_at = v / 100.0,
            BREAKS_PULL => own.breaks_pull = v,
            BREAKS_STEP => own.breaks_step = (v / 100.0).min(Blow::LARGEST_STEP),
            FOLLOW => own.follow = v,
            ADDED => own.added = (v / 100.0).min(Blow::MOST_ADDED),
            _ => {}
        },
        _ => {}
    }
}

/// The settings in words: the text key of each, and its value.
pub(super) fn said(
    kind: StudyKind,
    own: Blow,
    f: &NumberFormat,
    lang: Lang,
) -> Vec<(&'static str, String)> {
    let number = |v| f.result_number(Quantity::Real, v);
    let mut out = Vec::new();
    match kind {
        StudyKind::Drop(d) => out.push((HEIGHT, f.result(Quantity::Length, d.height))),
        StudyKind::Impact(h) => match h.thrown {
            Some(t) => out.extend(thrown::said(t, f, lang)),
            None => out.push((SPEED, number(h.speed))),
        },
        _ => {}
    }
    if !thrown::is(kind) {
        out.extend(way_said(own, f, lang));
    }
    out.push((FRICTION, number(own.friction)));
    if let Some(s) = own.sliding {
        out.push((MOVING, number(s.friction)));
        out.push((FALLS, number(s.falls)));
    }
    if own.itself {
        out.push((ITSELF, tr(lang, "ana_yes").to_owned()));
    }
    if let StudyKind::Drop(d) = kind {
        out.extend(d.floor.map(|n| (SLANTED, n.map(number).join(", "))));
    }
    if own.added > 0.0 {
        out.push((ADDED, number(100.0 * own.added)));
    }
    if own.filter > 0 {
        out.push((FILTER, tr(lang, CLASSES[class_of(own)]).to_owned()));
    }
    if own.breaks_at > 0.0 {
        out.push((BREAKS_AT, number(100.0 * own.breaks_at)));
    }
    if own.breaks_pull > 0.0 {
        out.push((BREAKS_PULL, f.result(Quantity::Pressure, own.breaks_pull)));
    }
    if own.breaks_step > 0.0 {
        out.push((BREAKS_STEP, number(100.0 * own.breaks_step)));
    }
    out
}

fn way_said(own: Blow, f: &NumberFormat, lang: Lang) -> Vec<(&'static str, String)> {
    let number = |v| f.result_number(Quantity::Real, v);
    let mut out = Vec::new();
    let toward = tr(lang, Toward::KEYS[own.toward.index()]);
    out.push((
        TOWARD,
        match own.along {
            Some(d) => d.map(number).join(", "),
            None => toward.to_owned(),
        },
    ));
    if own.turns != 0.0 {
        out.push((TURNS, f.result(Quantity::AngularVelocity, own.turns)));
        let about = tr(lang, Toward::KEYS[own.about.index()]);
        out.push((ABOUT, about.to_owned()));
    }
    out
}
