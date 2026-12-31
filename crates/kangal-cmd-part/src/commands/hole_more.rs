// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of Hole for a head under the face, ground cleared flat, a recess at
//! the far end, the play of printed holes and the part's own threads
//! (docs/design/hole-extras.md).

use crate::command::{number_text, Field, FieldValue, FIELD_DECIMALS};
use crate::doc::{FarHead, Hole, HoleRules, LimitType, ThreadStandard};

const FLAT: &str = "f_hole_flat_on";
const FLAT_DIAMETER: &str = "f_hole_flat";
const UNDER: &str = "f_hole_under";
const FAR: &str = "f_hole_far";
const FAR_DIAMETER: &str = "f_hole_far_diameter";
const FAR_DEPTH: &str = "f_hole_far_depth";
const FAR_ANGLE: &str = "f_hole_far_angle";
const PLAY: &str = "f_hole_play";
/// What is cut with the play.
pub const PLAY_SUM: &str = "f_hole_play_sum";
const OWN: &str = "f_thread_own";
/// How the taper pipe thread is measured.
pub const GAUGE: &str = "f_thread_gauge";

/// The Recess at the Far End list.
pub const FAR_HEADS: &[&str] = &["hf_none", "hf_bore", "hf_sink"];

fn row(key: &'static str, value: FieldValue) -> Field {
    Field { key, value }
}

/// The rows that belong to the thread: the part's own sizes, and where a taper
/// one has its size.
pub fn thread_rows(hole: &Hole, rules: &HoleRules) -> Vec<Field> {
    let mut rows = Vec::new();
    if hole.thread.standard == ThreadStandard::Custom && !rules.threads.is_empty() {
        let names = rules.threads.iter().map(|t| crate::intern::text(&t.name));
        let names = std::iter::once("thread_own_none").chain(names).collect();
        let at = crate::thread::own_in(rules, hole);
        rows.push(row(
            OWN,
            FieldValue::Choice {
                options: crate::intern::list(names),
                selected: at.map_or(0, |i| i + 1),
            },
        ));
    }
    if hole.thread.standard == ThreadStandard::PipeTaper {
        rows.push(row(GAUGE, FieldValue::Text));
    }
    rows
}

/// The rows under More.
pub fn more_rows(hole: &Hole, play: f64) -> Vec<Field> {
    let mut rows = Vec::new();
    if hole.kind.has_head_diameter() {
        let under = hole.more.under.unwrap_or(0.0);
        rows.push(row(UNDER, FieldValue::Length(under)));
    }
    rows.push(row(FLAT, FieldValue::Bool(hole.more.flat.is_some())));
    if let Some(d) = hole.more.flat {
        rows.push(row(FLAT_DIAMETER, FieldValue::Length(d)));
    }
    if hole.limit.kind != LimitType::Dimension || hole.more.far.is_some() {
        rows.push(row(
            FAR,
            FieldValue::Choice {
                options: FAR_HEADS,
                selected: match hole.more.far {
                    None => 0,
                    Some(FarHead::Bore { .. }) => 1,
                    Some(FarHead::Sink { .. }) => 2,
                },
            },
        ));
    }
    match hole.more.far {
        Some(FarHead::Bore { diameter, depth }) => {
            rows.push(row(FAR_DIAMETER, FieldValue::Length(diameter)));
            rows.push(row(FAR_DEPTH, FieldValue::Length(depth)));
        }
        Some(FarHead::Sink { diameter, angle }) => {
            rows.push(row(FAR_DIAMETER, FieldValue::Length(diameter)));
            rows.push(row(FAR_ANGLE, FieldValue::Angle(angle)));
        }
        None => {}
    }
    rows.push(row(PLAY, FieldValue::Length(play)));
    if play != 0.0 {
        rows.push(row(PLAY_SUM, FieldValue::Text));
    }
    rows
}

/// Is `key` the row of the part's own threads?
pub fn is_own(key: &str) -> bool {
    key == OWN
}

/// Is a row under More in use?
pub fn refined(hole: &Hole, play: f64) -> bool {
    let more = &hole.more;
    more.far.is_some() || more.under.is_some() || more.flat.is_some() || play != 0.0
}

/// The text of a row that has one: `5.5 + 0.3 = 5.8 mm`, the gauge plane.
/// `cut` is the play this hole gets.
pub fn text(hole: &Hole, cut: f64, key: &str) -> Option<String> {
    let mm = |v: f64| number_text(v, FIELD_DECIMALS);
    match key {
        PLAY_SUM => {
            let d = hole.diameter;
            Some(format!("{} + {} = {} mm", mm(d), mm(cut), mm(d + cut)))
        }
        GAUGE => {
            let size = crate::thread::row_of(&hole.thread)?;
            let name = crate::thread::table(hole.thread.standard)[size].name;
            let [length, end] = crate::thread::gauge(name)?;
            let at = hole.thread.diameter;
            Some(format!("{} mm: {} -> {} mm", mm(length), mm(at), mm(end)))
        }
        _ => None,
    }
}

/// Takes a row's new value; `false` when `key` is another row.
pub fn set(hole: &mut Hole, rules: &mut HoleRules, key: &str, value: &FieldValue) -> bool {
    let widest = hole.diameter.max(match hole.kind.has_head_diameter() {
        true => hole.head_diameter,
        false => 0.0,
    });
    let more = &mut hole.more;
    match (key, value) {
        (FLAT, FieldValue::Bool(on)) => {
            more.flat = on.then(|| more.flat.unwrap_or(widest + 4.0));
        }
        (FLAT_DIAMETER, FieldValue::Length(v)) => more.flat = Some(*v),
        (UNDER, FieldValue::Length(v)) => more.under = (*v != 0.0).then_some(*v),
        (FAR, FieldValue::Choice { selected, .. }) => {
            // The size of the head at the mouth, or one in its proportions.
            let diameter = match (&more.far, hole.kind.has_head_diameter()) {
                (Some(far), _) => far.diameter(),
                (None, true) => hole.head_diameter,
                (None, false) => 1.6 * hole.diameter,
            };
            more.far = match selected {
                1 => Some(FarHead::Bore {
                    diameter,
                    depth: match hole.kind.has_head_depth() {
                        true => hole.head_depth,
                        false => hole.diameter / 2.0,
                    },
                }),
                2 => Some(FarHead::Sink {
                    diameter,
                    angle: 90f64.to_radians(),
                }),
                _ => None,
            };
        }
        (FAR_DIAMETER, FieldValue::Length(v)) => {
            if let Some(far) = &mut more.far {
                *far.diameter_mut() = *v;
            }
        }
        (FAR_DEPTH, FieldValue::Length(v)) => {
            if let Some(FarHead::Bore { depth, .. }) = &mut more.far {
                *depth = *v;
            }
        }
        (FAR_ANGLE, FieldValue::Angle(v)) => {
            if let Some(FarHead::Sink { angle, .. }) = &mut more.far {
                *angle = *v;
            }
        }
        (PLAY, FieldValue::Length(v)) => rules.play = (*v != 0.0).then_some(*v),
        (OWN, FieldValue::Choice { selected, .. }) => {
            match selected.checked_sub(1).and_then(|i| rules.threads.get(i)) {
                Some(thread) => thread.give(hole),
                None => more.own_thread = None,
            }
        }
        _ => return false,
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::{FeatureId, OwnThread};

    #[test]
    fn an_own_thread_fills_the_values_and_the_play_is_said() {
        let mut hole = Hole::new(FeatureId(1));
        hole.thread.threaded = true;
        let mut rules = HoleRules {
            play: None,
            threads: vec![OwnThread {
                name: "Camera".into(),
                diameter: 6.35,
                pitch: 1.27,
                drill: Some(5.1),
                fifty_five: false,
            }],
        };
        let choose = |selected| FieldValue::Choice {
            options: &[],
            selected,
        };
        assert!(set(&mut hole, &mut rules, OWN, &choose(1)));
        assert_eq!((hole.diameter, hole.thread.pitch), (5.1, 1.27));
        assert_eq!(thread_rows(&hole, &rules).len(), 1);
        assert!(set(&mut hole, &mut rules, PLAY, &FieldValue::Length(0.3)));
        assert_eq!(rules.play, Some(0.3));
        hole.diameter = 5.5;
        let said = text(&hole, 0.3, PLAY_SUM);
        assert_eq!(said.as_deref(), Some("5.5 + 0.3 = 5.8 mm"));
    }
}
