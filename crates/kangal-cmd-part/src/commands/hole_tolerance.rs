// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of a hole's diameter tolerance, under More
//! (docs/design/features.md §8, "Tolerance"): none, typed deviations, or a
//! class of ISO 286 with the two sizes it allows.

use crate::command::{Field, FieldValue};
use crate::doc::{Hole, HoleTolerance};

const KIND: &str = "f_hole_tolerance";
const UPPER: &str = "f_hole_tolerance_upper";
const LOWER: &str = "f_hole_tolerance_lower";
const CLASS: &str = "f_hole_tolerance_class";
const LIMITS: &str = "f_hole_tolerance_limits";

pub const HOLE_TOLERANCES: &[&str] = &["htol_none", "htol_deviations", "htol_class"];

/// The class a hole starts with.
const USUAL: &str = "H7";

pub fn rows(hole: &Hole) -> Vec<Field> {
    let selected = match &hole.tolerance {
        None => 0,
        Some(HoleTolerance::Deviations { .. }) => 1,
        Some(HoleTolerance::Class(_)) => 2,
    };
    let mut out = Vec::new();
    let mut row = |key, value| out.push(Field { key, value });
    row(
        KIND,
        FieldValue::Choice {
            options: HOLE_TOLERANCES,
            selected,
        },
    );
    match &hole.tolerance {
        None => return out,
        Some(HoleTolerance::Deviations { upper, lower }) => {
            row(UPPER, FieldValue::Length(*upper));
            row(LOWER, FieldValue::Length(*lower));
        }
        Some(HoleTolerance::Class(_)) => row(CLASS, FieldValue::Edit),
    }
    row(LIMITS, FieldValue::Text);
    out
}

/// Takes a row's new value; `false` when `key` is another row.
pub fn set(hole: &mut Hole, key: &str, value: &FieldValue) -> bool {
    match (key, value) {
        (KIND, FieldValue::Choice { selected, .. }) => {
            hole.tolerance = match (selected, hole.tolerance.take()) {
                (0, _) => None,
                (1, old @ Some(HoleTolerance::Deviations { .. })) => old,
                (1, old) => {
                    // The deviations of the class it had.
                    let now = old.and_then(|t| t.deviations(hole.diameter).ok());
                    let (upper, lower) = now.unwrap_or((0.1, -0.1));
                    Some(HoleTolerance::Deviations { upper, lower })
                }
                (_, old @ Some(HoleTolerance::Class(_))) => old,
                _ => Some(HoleTolerance::Class(USUAL.into())),
            };
        }
        (UPPER, FieldValue::Length(v)) => {
            if let Some(HoleTolerance::Deviations { upper, .. }) = &mut hole.tolerance {
                *upper = *v;
            }
        }
        (LOWER, FieldValue::Length(v)) => {
            if let Some(HoleTolerance::Deviations { lower, .. }) = &mut hole.tolerance {
                *lower = *v;
            }
        }
        _ => return false,
    }
    true
}

/// The text of a text row; `None` when `key` is another row.
pub fn text(hole: &Hole, key: &str) -> Option<String> {
    let tolerance = hole.tolerance.as_ref();
    Some(match (key, tolerance) {
        (CLASS, Some(HoleTolerance::Class(class))) => class.clone(),
        (LIMITS, Some(t)) => match t.deviations(hole.diameter) {
            Ok((upper, lower)) => {
                format!(
                    "{:.3} .. {:.3} mm",
                    hole.diameter + lower,
                    hole.diameter + upper
                )
            }
            Err(_) => String::new(),
        },
        (CLASS | LIMITS, _) => String::new(),
        _ => return None,
    })
}

/// Takes a typed text; `false` when `key` is another row.
pub fn set_text(hole: &mut Hole, key: &str, text: &str) -> bool {
    if key == CLASS {
        hole.tolerance = Some(HoleTolerance::Class(text.trim().to_string()));
    }
    key == CLASS
}

/// Why the tolerance cannot be of this hole.
pub fn refused(hole: &Hole) -> Option<&'static str> {
    let t = hole.tolerance.as_ref()?;
    t.deviations(hole.diameter).err()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::FeatureId;

    fn pick(selected: usize) -> FieldValue {
        FieldValue::Choice {
            options: HOLE_TOLERANCES,
            selected,
        }
    }

    #[test]
    fn a_class_shows_its_two_sizes_and_becomes_deviations() {
        let mut h = Hole::new(FeatureId(1));
        assert_eq!(rows(&h).len(), 1);
        set(&mut h, KIND, &pick(2));
        assert_eq!(text(&h, CLASS).as_deref(), Some("H7"));
        assert_eq!(text(&h, LIMITS).as_deref(), Some("10.000 .. 10.015 mm"));
        set(&mut h, KIND, &pick(1));
        let was = HoleTolerance::Deviations {
            upper: 0.015,
            lower: 0.0,
        };
        assert_eq!(h.tolerance, Some(was));
        set(&mut h, LOWER, &FieldValue::Length(0.02));
        assert_eq!(refused(&h), Some("err_tolerance_order"));
        set(&mut h, KIND, &pick(0));
        assert_eq!((refused(&h), h.tolerance), (None, None));
    }

    #[test]
    fn a_shaft_class_is_refused() {
        let mut h = Hole::new(FeatureId(1));
        assert!(set_text(&mut h, CLASS, " g6 "));
        assert_eq!(refused(&h), Some("err_hole_tolerance_class"));
        assert_eq!(text(&h, LIMITS).as_deref(), Some(""));
    }
}
