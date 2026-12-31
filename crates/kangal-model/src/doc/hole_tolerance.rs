// SPDX-License-Identifier: AGPL-3.0-or-later
//! How far the diameter of a finished hole may be off its value
//! (docs/design/features.md §8, "Tolerance"). It is said, not modelled: the
//! hole is cut at its diameter, and a drawing writes the tolerance with it.

use serde::{Deserialize, Serialize};

/// The tolerance of a hole's diameter.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum HoleTolerance {
    /// Deviations from the diameter (mm): `+0.1 / -0.05`.
    Deviations { upper: f64, lower: f64 },
    /// A tolerance class of ISO 286 for holes: `"H7"`.
    Class(String),
}

impl HoleTolerance {
    /// The upper and lower deviation at `diameter` (mm).
    pub fn deviations(&self, diameter: f64) -> Result<(f64, f64), &'static str> {
        match self {
            HoleTolerance::Deviations { upper, lower } => {
                if !(upper.is_finite() && lower.is_finite() && upper >= lower) {
                    return Err("err_tolerance_order");
                }
                if diameter + lower <= 0.0 {
                    return Err("err_hole_tolerance_size");
                }
                Ok((*upper, *lower))
            }
            HoleTolerance::Class(class) => {
                use kangal_standard::iso286;
                let hole = iso286::ToleranceClass::parse(class);
                if !hole.is_ok_and(|c| c.is_hole()) {
                    return Err("err_hole_tolerance_class");
                }
                iso286::deviations(class, diameter).map_err(|why| match why {
                    iso286::FitError::NoValues(_) | iso286::FitError::Sizes { .. } => {
                        "err_hole_tolerance_no_values"
                    }
                    _ => "err_hole_tolerance_class",
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_class_gives_the_deviations_of_its_diameter() {
        let h7 = HoleTolerance::Class("H7".into());
        assert_eq!(h7.deviations(25.0), Ok((0.021, 0.0)));
        assert_eq!(h7.deviations(10.0), Ok((0.015, 0.0)));
        // A shaft's class, a word, and a size the tables do not hold.
        for class in ["g6", "tight", ""] {
            let t = HoleTolerance::Class(class.into());
            assert_eq!(t.deviations(25.0), Err("err_hole_tolerance_class"));
        }
        assert_eq!(h7.deviations(800.0), Err("err_hole_tolerance_class"));
        // A class of the standard whose values have to be typed.
        for class in ["Z7", "J7"] {
            let t = HoleTolerance::Class(class.into());
            assert_eq!(t.deviations(25.0), Err("err_hole_tolerance_no_values"));
        }
        let t7 = HoleTolerance::Class("T7".into());
        assert_eq!(t7.deviations(20.0), Err("err_hole_tolerance_no_values"));
        assert_eq!(t7.deviations(28.0), Ok((-0.033, -0.054)));
    }

    #[test]
    fn typed_deviations_must_be_in_order_and_leave_a_hole() {
        let t = |upper, lower| HoleTolerance::Deviations { upper, lower }.deviations(2.0);
        assert_eq!(t(0.1, -0.05), Ok((0.1, -0.05)));
        assert_eq!(t(-0.1, 0.1), Err("err_tolerance_order"));
        assert_eq!(t(0.0, -2.0), Err("err_hole_tolerance_size"));
    }
}
