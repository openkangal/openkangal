// SPDX-License-Identifier: AGPL-3.0-or-later
//! A radius that changes along a curve: given at places on it, a smooth
//! step between two of them, flat before the first and past the last.

use crate::tol;
use std::fmt;

/// Radii at growing fractions (0 to 1) of a curve's length.
#[derive(Clone, Debug, PartialEq)]
pub struct RadiusLaw(Vec<(f64, f64)>);

/// Why radii make no law.
#[derive(Clone, Debug, PartialEq)]
pub enum RadiusLawError {
    Empty,
    BadRadius(f64),
    Count { radii: usize, places: usize },
    BadPlace(f64),
    NotGrowing,
}

impl fmt::Display for RadiusLawError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use RadiusLawError::*;
        match self {
            Empty => write!(f, "a variable pipe needs at least one radius"),
            BadRadius(r) => write!(f, "every radius must be above zero (one is {r})"),
            Count { radii, places } => write!(
                f,
                "{radii} radii need as many places along the curve, not {places}"
            ),
            BadPlace(t) => write!(
                f,
                "the places along the curve are fractions of its length from 0 to 1 (one is {t})"
            ),
            NotGrowing => write!(
                f,
                "the places along the curve must grow from one radius to the next"
            ),
        }
    }
}

impl std::error::Error for RadiusLawError {}

impl RadiusLaw {
    /// `radii` at the fractions `places`; spread evenly when there are none.
    pub fn new(radii: &[f64], places: &[f64]) -> Result<RadiusLaw, RadiusLawError> {
        if radii.is_empty() {
            return Err(RadiusLawError::Empty);
        }
        if let Some(r) = radii.iter().find(|r| !r.is_finite() || **r <= tol::LINEAR) {
            return Err(RadiusLawError::BadRadius(*r));
        }
        let gaps = (radii.len() - 1).max(1) as f64;
        let places = if places.is_empty() {
            (0..radii.len()).map(|i| i as f64 / gaps).collect()
        } else {
            places.to_vec()
        };
        if places.len() != radii.len() {
            return Err(RadiusLawError::Count {
                radii: radii.len(),
                places: places.len(),
            });
        }
        if let Some(t) = places.iter().find(|t| !(0.0..=1.0).contains(*t)) {
            return Err(RadiusLawError::BadPlace(*t));
        }
        if places.windows(2).any(|w| w[1] <= w[0]) {
            return Err(RadiusLawError::NotGrowing);
        }
        Ok(RadiusLaw(
            places.into_iter().zip(radii.iter().copied()).collect(),
        ))
    }

    /// The radius at the fraction `s`.
    pub fn at(&self, s: f64) -> f64 {
        let RadiusLaw(law) = self;
        let k = law.partition_point(|w| w.0 < s);
        if k == 0 {
            return law[0].1;
        }
        let Some(&(b, rb)) = law.get(k) else {
            return law[k - 1].1;
        };
        let (a, ra) = law[k - 1];
        let x = (s - a) / (b - a);
        ra + (rb - ra) * x * x * (3.0 - 2.0 * x)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn radii_step_smoothly_and_stay_flat_outside() {
        let law = RadiusLaw::new(&[2.0, 4.0], &[0.25, 0.75]).unwrap();
        assert_eq!([law.at(0.0), law.at(0.25), law.at(1.0)], [2.0, 2.0, 4.0]);
        assert!((law.at(0.5) - 3.0).abs() < 1e-12);
        let even = RadiusLaw::new(&[1.0, 2.0, 3.0], &[]).unwrap();
        assert_eq!(even.at(0.5), 2.0);
        assert_eq!(RadiusLaw::new(&[1.0], &[]).unwrap().at(0.7), 1.0);
    }

    #[test]
    fn wrong_radii_and_places_are_refused() {
        use RadiusLawError::*;
        assert_eq!(RadiusLaw::new(&[], &[]), Err(Empty));
        assert_eq!(RadiusLaw::new(&[0.0], &[]), Err(BadRadius(0.0)));
        assert_eq!(RadiusLaw::new(&[1.0], &[2.0]), Err(BadPlace(2.0)));
        let back = RadiusLaw::new(&[1.0, 2.0], &[0.5, 0.5]);
        assert_eq!(back, Err(NotGrowing));
    }
}
