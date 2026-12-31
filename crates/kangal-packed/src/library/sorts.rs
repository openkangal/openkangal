// SPDX-License-Identifier: AGPL-3.0-or-later
//! Numbers on their way into the sorts a model has.

use crate::description::Sort;
use crate::PackedError;

/// `v` where only whole numbers from `least` to `most` go.
pub fn whole(v: f64, least: f64, most: f64) -> Result<f64, PackedError> {
    match v.fract() == 0.0 && (least..=most).contains(&v) {
        true => Ok(v),
        false => Err(PackedError::Unfit(format!(
            "{v} is not a whole number from {least} to {most}"
        ))),
    }
}

/// Up to here every whole number is one as `f64` too.
const EXACT: f64 = 9_007_199_254_740_992.0;

/// `v` as it can be given to a variable of `sort`.
pub fn fitting(sort: Sort, v: f64) -> Result<f64, PackedError> {
    match sort {
        Sort::Float64 | Sort::Float32 => Ok(v),
        Sort::Boolean => whole(v, 0.0, 1.0),
        Sort::Int8 => whole(v, -128.0, 127.0),
        Sort::UInt8 => whole(v, 0.0, 255.0),
        Sort::Int16 => whole(v, -32_768.0, 32_767.0),
        Sort::UInt16 => whole(v, 0.0, 65_535.0),
        Sort::Int32 => whole(v, f64::from(i32::MIN), f64::from(i32::MAX)),
        Sort::UInt32 => whole(v, 0.0, f64::from(u32::MAX)),
        Sort::Int64 | Sort::Enumeration => whole(v, -EXACT, EXACT),
        Sort::UInt64 => whole(v, 0.0, EXACT),
        Sort::String | Sort::Binary | Sort::Clock => Err(no_number()),
    }
}

pub fn no_number() -> PackedError {
    PackedError::Unfit("texts, bytes and clocks are not read or set".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_that_would_be_changed_is_refused() {
        assert_eq!(fitting(Sort::Int32, -3.0).unwrap(), -3.0);
        assert_eq!(fitting(Sort::Float32, 0.1).unwrap(), 0.1);
        for (sort, v) in [
            (Sort::Int32, 0.5),
            (Sort::UInt8, 256.0),
            (Sort::Boolean, 2.0),
            (Sort::UInt64, -1.0),
            (Sort::Int64, f64::NAN),
            (Sort::String, 1.0),
        ] {
            assert!(fitting(sort, v).is_err(), "{sort:?} {v}");
        }
    }
}
