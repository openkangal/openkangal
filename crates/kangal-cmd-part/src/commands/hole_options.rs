// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of Hole for a screw, and those under More
//! (docs/design/part-options.md §3): the screw size and fit that set the
//! diameters, a hole at every point of the positioning sketch, a
//! countersink given by its depth, a left-hand thread, the tolerance of the
//! diameter. They only change the
//! hole's values; of a screw its name is kept too.

use super::hole_tolerance;
use crate::command::{Field, FieldValue};
use crate::doc::{Hole, HoleType};
use crate::screw_holes::{self, Fit, SCREWS, SCREW_NAMES};

const SCREW: &str = "f_hole_screw";
const FIT: &str = "f_hole_fit";
const NO_HEAD: &str = "f_hole_screw_note";
const ALL_POINTS: &str = "f_hole_all_points";
const SINK_DEPTH: &str = "f_hole_sink_depth";
const LEFT: &str = "f_thread_left";

/// The Fit list, in `Fit::ALL` order.
pub const FITS: &[&str] = &["fit_close", "fit_normal", "fit_loose"];

fn row(key: &'static str, value: FieldValue) -> Field {
    Field { key, value }
}

/// The screw a hole is for: the one it was given, else the one the values
/// are of. A plain hole has only its diameter to go by, and a loose one is
/// as likely a round number typed (10 mm is the loose fit of M8), so that is
/// no screw's until chosen.
fn screw_of(hole: &Hole) -> Option<(usize, Fit)> {
    screw_holes::chosen(hole).or_else(|| {
        screw_holes::of(hole).filter(|(_, fit)| hole.kind != HoleType::Simple || *fit != Fit::Loose)
    })
}

/// The Screw size and Fit rows: of a plain or headed hole that is not
/// threaded.
pub fn screw_rows(hole: &Hole) -> Vec<Field> {
    if hole.thread.threaded || hole.kind == HoleType::Tapered {
        return Vec::new();
    }
    let now = screw_of(hole);
    let mut rows = vec![row(
        SCREW,
        FieldValue::Choice {
            options: SCREW_NAMES,
            selected: now.map_or(0, |(i, _)| i + 1),
        },
    )];
    if let Some((i, fit)) = now {
        rows.push(row(
            FIT,
            FieldValue::Choice {
                options: FITS,
                selected: fit as usize,
            },
        ));
        // A size no such head is made for: only the hole is set.
        if !screw_holes::apply(&SCREWS[i], &mut hole.clone(), fit) {
            rows.push(row(NO_HEAD, FieldValue::Info("hole_screw_no_head")));
        }
    }
    rows
}

/// The depth of the cone of a countersink.
fn sink_depth(hole: &Hole) -> f64 {
    (hole.head_diameter - hole.diameter) / 2.0 / (hole.head_angle / 2.0).tan()
}

/// Is `key` a row that makes the hole one for a screw?
pub fn is_screw(key: &str) -> bool {
    matches!(key, SCREW | FIT)
}

/// The rows under More.
pub fn more_rows(hole: &Hole) -> Vec<Field> {
    let mut rows = vec![row(ALL_POINTS, FieldValue::Bool(hole.all_points))];
    if hole.kind == HoleType::Countersunk {
        rows.push(row(SINK_DEPTH, FieldValue::Length(sink_depth(hole))));
    }
    if hole.thread.threaded {
        rows.push(row(LEFT, FieldValue::Bool(hole.thread.left_handed)));
    }
    rows.extend(hole_tolerance::rows(hole));
    rows
}

/// Is a row under More in use?
pub fn refined(hole: &Hole) -> bool {
    hole.all_points || hole.tolerance.is_some() || (hole.thread.threaded && hole.thread.left_handed)
}

/// Takes a row's new value; `false` when `key` is another row.
pub fn set(hole: &mut Hole, key: &str, value: &FieldValue) -> bool {
    match (key, value) {
        (SCREW, FieldValue::Choice { selected, .. }) => {
            let fit = screw_of(hole).map_or(Fit::Normal, |(_, f)| f);
            match selected.checked_sub(1).and_then(|i| SCREWS.get(i)) {
                Some(size) => {
                    screw_holes::apply(size, hole, fit);
                }
                // No size: the values stay, to be typed.
                None => hole.screw = None,
            }
        }
        (FIT, FieldValue::Choice { selected, .. }) => {
            if let (Some((i, _)), Some(&fit)) = (screw_of(hole), Fit::ALL.get(*selected)) {
                screw_holes::apply(&SCREWS[i], hole, fit);
            }
        }
        (ALL_POINTS, FieldValue::Bool(v)) => hole.all_points = *v,
        // The depth of the cone sets its diameter, at the angle it has.
        (SINK_DEPTH, FieldValue::Length(v)) => {
            hole.head_diameter = hole.diameter + 2.0 * v * (hole.head_angle / 2.0).tan();
        }
        (LEFT, FieldValue::Bool(v)) => hole.thread.left_handed = *v,
        _ => return hole_tolerance::set(hole, key, value),
    }
    true
}

/// Gives `hole` the type `kind`. A screw it was given, or one its head shows,
/// gets that type's head; a diameter that only happens to be a screw's
/// changes nothing else. A tapped hole gets the head of the screw that goes
/// into it and keeps its diameter.
pub fn set_kind(hole: &mut Hole, kind: HoleType) {
    let screw = screw_holes::chosen(hole)
        .or_else(|| screw_of(hole).filter(|_| hole.kind != HoleType::Simple));
    hole.kind = kind;
    if hole.thread.threaded {
        screw_holes::head_for_thread(hole);
    } else if let Some((i, fit)) = screw {
        screw_holes::apply(&SCREWS[i], hole, fit);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::FeatureId;

    fn screw(name: &str) -> FieldValue {
        FieldValue::Choice {
            options: SCREW_NAMES,
            selected: SCREW_NAMES.iter().position(|n| *n == name).unwrap(),
        }
    }

    #[test]
    fn a_screw_keeps_its_size_through_a_change_of_type() {
        let mut h = Hole::new(FeatureId(1));
        assert!(set(&mut h, SCREW, &screw("M8")));
        assert_eq!(h.diameter, 9.0);
        set_kind(&mut h, HoleType::Counterbored);
        assert_eq!((h.head_diameter, h.head_depth), (15.0, 8.6));
        let close = FieldValue::Choice {
            options: FITS,
            selected: 0,
        };
        set(&mut h, FIT, &close);
        assert_eq!((h.diameter, h.head_diameter), (8.4, 15.0));
        set_kind(&mut h, HoleType::Countersunk);
        assert_eq!(h.head_diameter, 17.92);
        assert_eq!(screw_rows(&h).len(), 2);
        // No countersink is made for M24: the hole alone, and a note.
        set(&mut h, SCREW, &screw("M24"));
        assert_eq!(screw_rows(&h).last().unwrap().key, NO_HEAD);
    }

    #[test]
    fn a_round_diameter_is_no_screw_until_one_is_chosen() {
        // 10 mm, the default, is also the loose fit of M8.
        let mut h = Hole::new(FeatureId(1));
        assert_eq!(h.diameter, 10.0);
        let before = h.clone();
        assert_eq!(screw_rows(&h).len(), 1);
        set_kind(&mut h, HoleType::Counterbored);
        assert_eq!(
            (h.head_diameter, h.head_depth),
            (before.head_diameter, before.head_depth)
        );
        // A size chosen then has the normal fit.
        set(&mut h, SCREW, &screw("M6"));
        assert_eq!(
            (h.diameter, h.head_diameter, h.head_depth),
            (6.6, 11.0, 6.4)
        );
        // Loose, chosen on a plain hole, stays shown.
        let mut h = before;
        set(&mut h, SCREW, &screw("M8"));
        let loose = FieldValue::Choice {
            options: FITS,
            selected: 2,
        };
        set(&mut h, FIT, &loose);
        assert_eq!(h.diameter, 10.0);
        assert_eq!(screw_rows(&h).len(), 2);
    }

    #[test]
    fn a_countersink_depth_sets_its_diameter() {
        let mut h = Hole {
            kind: HoleType::Countersunk,
            diameter: 6.0,
            head_angle: 90f64.to_radians(),
            ..Hole::new(FeatureId(1))
        };
        set(&mut h, SINK_DEPTH, &FieldValue::Length(2.5));
        assert!((h.head_diameter - 11.0).abs() < 1e-9);
        assert!((sink_depth(&h) - 2.5).abs() < 1e-9);
    }
}
