// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of a hole's bottom and taper (docs/design/features.md §8): the
//! Bottom list, which an up-to limit gives a third entry, and the taper by
//! an angle or by a second diameter.

use crate::command::{Field, FieldValue};
use crate::doc::{Hole, HoleBottom, HoleType, LimitType};

const BOTTOM: &str = "f_hole_bottom";
const BOTTOM_ANGLE: &str = "f_hole_bottom_angle";
const TAPER_BY: &str = "f_hole_taper_by";
const TAPER: &str = "f_hole_taper";
const END: &str = "f_hole_end_diameter";

/// The Bottom list of a blind hole, and of one up to a limit.
pub const HOLE_BOTTOMS: &[&str] = &["hb_flat", "hb_v"];
pub const HOLE_LIMIT_BOTTOMS: &[&str] = &["hb_flat", "hb_v", "hb_trimmed"];

/// What sets a taper.
pub const HOLE_TAPERS: &[&str] = &["htb_angle", "htb_diameter"];

fn choice(key: &'static str, options: &'static [&'static str], selected: usize) -> Field {
    let value = FieldValue::Choice { options, selected };
    Field { key, value }
}

/// The Bottom rows.
pub fn rows(hole: &Hole) -> Vec<Field> {
    let v = usize::from(hole.bottom == HoleBottom::V);
    let mut rows = vec![if hole.limit.kind == LimitType::Dimension {
        choice(BOTTOM, HOLE_BOTTOMS, v)
    } else {
        choice(
            BOTTOM,
            HOLE_LIMIT_BOTTOMS,
            if hole.trimmed() { 2 } else { v },
        )
    }];
    if v == 1 && !hole.trimmed() {
        rows.push(Field {
            key: BOTTOM_ANGLE,
            value: FieldValue::Angle(hole.bottom_angle),
        });
    }
    rows
}

/// The rows of a tapered hole's taper; none of another type's.
pub fn taper_rows(hole: &Hole) -> Vec<Field> {
    if hole.kind != HoleType::Tapered {
        return Vec::new();
    }
    let by = usize::from(hole.end_diameter.is_some());
    let (key, value) = match hole.end_diameter {
        Some(d) => (END, FieldValue::Length(d)),
        None => (TAPER, FieldValue::Angle(hole.taper)),
    };
    vec![choice(TAPER_BY, HOLE_TAPERS, by), Field { key, value }]
}

/// Takes a row's new value; `false` when `key` is another row.
pub fn set(hole: &mut Hole, key: &str, value: &FieldValue) -> bool {
    match (key, value) {
        (BOTTOM, FieldValue::Choice { selected, .. }) => {
            hole.own_bottom = *selected < 2 && hole.limit.kind != LimitType::Dimension;
            match selected {
                0 => hole.bottom = HoleBottom::Flat,
                1 => hole.bottom = HoleBottom::V,
                _ => {}
            }
        }
        (BOTTOM_ANGLE, FieldValue::Angle(v)) => hole.bottom_angle = *v,
        (TAPER_BY, FieldValue::Choice { selected, .. }) => match (selected, hole.end_diameter) {
            (0, Some(end)) => {
                // The angle the diameters gave, where the depth is typed.
                if hole.limit.kind == LimitType::Dimension {
                    let angle = ((hole.diameter - end) / 2.0).atan2(hole.limit.length);
                    if angle >= 0.0 {
                        hole.taper = angle;
                    }
                }
                hole.end_diameter = None;
            }
            (1, None) => hole.end_diameter = Some(end_of(hole)),
            _ => {}
        },
        (TAPER, FieldValue::Angle(v)) => hole.taper = *v,
        (END, FieldValue::Length(v)) => hole.end_diameter = Some(*v),
        _ => return false,
    }
    true
}

/// The diameter a hole of a typed depth ends with; a little less than its
/// own where the limit alone knows the depth, or the angle closes it.
fn end_of(hole: &Hole) -> f64 {
    let end = hole.diameter - 2.0 * hole.limit.length * hole.taper.tan();
    if hole.limit.kind == LimitType::Dimension && end > 0.0 {
        end
    } else {
        0.8 * hole.diameter
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::FeatureId;

    fn pick(selected: usize) -> FieldValue {
        FieldValue::Choice {
            options: HOLE_LIMIT_BOTTOMS,
            selected,
        }
    }

    #[test]
    fn only_a_limit_can_trim_a_hole() {
        let mut h = Hole::new(FeatureId(1));
        assert_eq!(rows(&h), vec![choice(BOTTOM, HOLE_BOTTOMS, 0)]);
        h.limit.kind = LimitType::UpToNext;
        assert_eq!(rows(&h), vec![choice(BOTTOM, HOLE_LIMIT_BOTTOMS, 2)]);
        assert!(set(&mut h, BOTTOM, &pick(1)));
        assert_eq!((h.bottom, h.own_bottom), (HoleBottom::V, true));
        assert_eq!(rows(&h).len(), 2);
        assert!(set(&mut h, BOTTOM, &pick(2)));
        assert!(h.trimmed());
        assert_eq!(rows(&h).len(), 1);
    }

    #[test]
    fn a_taper_goes_over_to_its_diameter_and_back() {
        let mut h = Hole {
            kind: HoleType::Tapered,
            diameter: 12.0,
            taper: 0.1f64.atan(),
            ..Hole::new(FeatureId(1))
        };
        h.limit.length = 20.0;
        assert!(set(&mut h, TAPER_BY, &pick(1)));
        assert!((h.end_diameter.unwrap() - 8.0).abs() < 1e-9);
        set(&mut h, END, &FieldValue::Length(10.0));
        set(&mut h, TAPER_BY, &pick(0));
        assert!((h.taper.tan() - 0.05).abs() < 1e-12);
        assert_eq!(h.end_diameter, None);
    }
}
