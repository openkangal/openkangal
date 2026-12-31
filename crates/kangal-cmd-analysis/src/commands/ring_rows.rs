// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of Hole Rings: how many elements stand round the hole, and how many rings
//! there are up to where (docs/design/mesh-rings.md).

use crate::analysis::HoleRings;
use crate::command::{Field, FieldValue};

const AROUND: &str = "f_ana_rings_around";
/// 0 for the usual one.
const WIDTH: &str = "f_ana_rings_width";
/// 0 for the usual one.
const COUNT: &str = "f_ana_rings_count";

pub(super) fn rows(r: HoleRings, out: &mut Vec<Field>) {
    let [least, most] = HoleRings::AROUND_LIMITS;
    let around = FieldValue::Integer {
        value: r.around.into(),
        min: least.into(),
        max: most.into(),
    };
    let count = FieldValue::Integer {
        value: r.count.unwrap_or(0).into(),
        min: 0,
        max: HoleRings::MOST.into(),
    };
    let width = FieldValue::Length(r.width.unwrap_or(0.0));
    for (key, value) in [(AROUND, around), (WIDTH, width), (COUNT, count)] {
        out.push(Field { key, value });
    }
}

pub(super) fn set(r: &mut HoleRings, key: &str, value: FieldValue) {
    let [least, most] = HoleRings::AROUND_LIMITS;
    match (key, value) {
        (AROUND, FieldValue::Integer { value, .. }) => {
            r.around = value.clamp(least.into(), most.into()) as u32;
        }
        (WIDTH, FieldValue::Length(v)) if v >= 0.0 => r.width = (v > 0.0).then_some(v),
        (COUNT, FieldValue::Integer { value, .. }) => {
            let value = value.clamp(0, HoleRings::MOST.into()) as u32;
            r.count = (value > 0).then_some(value);
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn whole(value: i64) -> FieldValue {
        FieldValue::Integer {
            value,
            min: 0,
            max: 1000,
        }
    }

    #[test]
    fn nought_leaves_it_to_the_program() {
        let mut r = HoleRings::default();
        set(&mut r, AROUND, whole(3));
        set(&mut r, WIDTH, FieldValue::Length(2.5));
        set(&mut r, COUNT, whole(4));
        assert_eq!((r.around, r.width, r.count), (8, Some(2.5), Some(4)));
        set(&mut r, WIDTH, FieldValue::Length(0.0));
        set(&mut r, COUNT, whole(0));
        assert_eq!((r.width, r.count), (None, None));
        let mut out = Vec::new();
        rows(r, &mut out);
        let keys: Vec<_> = out.iter().map(|f| f.key).collect();
        assert_eq!(keys, [AROUND, WIDTH, COUNT]);
    }
}
