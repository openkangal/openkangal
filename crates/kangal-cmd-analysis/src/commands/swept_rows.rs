// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of Swept Layers: how many there are between the face chosen and the one
//! across from it, and which of them are thin (docs/design/swept-mesh.md).

use crate::analysis::{LocalSize, ShortAt, SweptLayers};
use crate::command::{Field, FieldValue};

const BY_SIZE: &str = "f_ana_swept_by_size";
const COUNT: &str = "f_ana_swept_count";
const RATIO: &str = "f_ana_swept_ratio";
const THIN: &str = "f_ana_swept_thin";
/// The number a dialog starts with once one is asked for.
const USUAL: u32 = 4;

const THIN_AT: &[&str] = &[
    "ana_swept_ends",
    "ana_swept_middle",
    "ana_swept_start",
    "ana_swept_end",
];

pub(super) fn rows(s: SweptLayers, out: &mut Vec<Field>) {
    let mut push = |key, value| out.push(Field { key, value });
    push(BY_SIZE, FieldValue::Bool(s.count.is_none()));
    if let Some(count) = s.count {
        let value = FieldValue::Integer {
            value: count.into(),
            min: 1,
            max: LocalSize::MOST.into(),
        };
        push(COUNT, value);
    }
    push(RATIO, FieldValue::Number(s.ratio));
    if s.ratio != 1.0 {
        let at = ShortAt::ALL.iter().position(|a| *a == s.short);
        let value = FieldValue::Choice {
            options: THIN_AT,
            selected: at.unwrap_or(0),
        };
        push(THIN, value);
    }
}

pub(super) fn set(s: &mut SweptLayers, key: &str, value: FieldValue) {
    match (key, value) {
        (BY_SIZE, FieldValue::Bool(on)) => {
            s.count = (!on).then(|| s.count.unwrap_or(USUAL));
        }
        (COUNT, FieldValue::Integer { value, .. }) => {
            s.count = Some(value.clamp(1, LocalSize::MOST.into()) as u32);
        }
        (RATIO, FieldValue::Number(v)) if (1.0..=100.0).contains(&v) => s.ratio = v,
        (THIN, FieldValue::Choice { selected, .. }) => {
            s.short = ShortAt::ALL.get(selected).copied().unwrap_or(s.short);
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(s: SweptLayers) -> Vec<&'static str> {
        let mut out = Vec::new();
        rows(s, &mut out);
        out.iter().map(|f| f.key).collect()
    }

    #[test]
    fn a_number_is_asked_for_only_where_it_counts() {
        let mut s = SweptLayers::default();
        assert_eq!(keys(s), [BY_SIZE, RATIO]);
        set(&mut s, BY_SIZE, FieldValue::Bool(false));
        assert_eq!((s.count, keys(s).len()), (Some(USUAL), 3));
        set(&mut s, RATIO, FieldValue::Number(3.0));
        set(&mut s, RATIO, FieldValue::Number(0.5));
        assert_eq!((s.ratio, keys(s).len()), (3.0, 4));
        let choose = FieldValue::Choice {
            options: THIN_AT,
            selected: 2,
        };
        set(&mut s, THIN, choose);
        assert_eq!(s.short, ShortAt::Start);
        set(&mut s, BY_SIZE, FieldValue::Bool(true));
        assert_eq!(s.count, None);
    }
}
