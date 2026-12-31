// SPDX-License-Identifier: AGPL-3.0-or-later
//! A value that somebody gives for each place of a face
//! (docs/design/values-by-place.md): a temperature or a heat that is not even.

use crate::error::HeatError;
use std::fmt;
use std::sync::Arc;

type At = dyn Fn([f64; 3]) -> Result<f64, String> + Send + Sync;

/// A number for each place, mm; or in words why there is none.
#[derive(Clone)]
pub struct PlaceField(Arc<At>);

impl PlaceField {
    pub fn new(at: impl Fn([f64; 3]) -> Result<f64, String> + Send + Sync + 'static) -> PlaceField {
        PlaceField(Arc::new(at))
    }

    /// The value at `place` of a condition called `name`.
    pub(crate) fn at(&self, name: &str, place: [f64; 3]) -> Result<f64, HeatError> {
        let refused = |why: &str| {
            let at = place.map(|x| format!("{x:.3}")).join(", ");
            HeatError::BadValue(format!("{name}: its value at ({at}): {why}:"))
        };
        match (self.0)(place) {
            Ok(v) if v.is_finite() => Ok(v),
            Ok(_) => Err(refused("it is not a number")),
            Err(why) => Err(refused(&why)),
        }
    }
}

impl fmt::Debug for PlaceField {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PlaceField")
    }
}

impl PartialEq for PlaceField {
    /// Two are equal when they are the same one.
    fn eq(&self, other: &PlaceField) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}
