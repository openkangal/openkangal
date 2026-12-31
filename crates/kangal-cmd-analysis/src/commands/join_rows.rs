// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of Join Faces: what the mesh makes of the details on the faces and edges
//! chosen (docs/design/mesh-joined-faces.md).

use crate::analysis::{Join, LocalSize};
use crate::command::{Field, FieldValue};

const HOW: &str = "f_ana_join_how";
const BELOW: &str = "f_ana_join_below";
const WAYS: &[&str] = &["ana_join_together", "ana_join_below", "ana_join_kept"];

pub(super) fn rows(join: Join, out: &mut Vec<Field>) {
    let selected = match join {
        Join::Together => 0,
        Join::Below(_) => 1,
        Join::Kept => 2,
    };
    out.push(Field {
        key: HOW,
        value: FieldValue::Choice {
            options: WAYS,
            selected,
        },
    });
    if let Join::Below(length) = join {
        out.push(Field {
            key: BELOW,
            value: FieldValue::Length(length),
        });
    }
}

/// Sets a row of `size`, whose own size is the length it begins with.
pub(super) fn set(size: &mut LocalSize, key: &str, value: FieldValue) {
    let next = match (key, value) {
        (HOW, FieldValue::Choice { selected: 0, .. }) => Join::Together,
        (HOW, FieldValue::Choice { selected: 1, .. }) => match size.joined {
            Some(Join::Below(length)) => Join::Below(length),
            _ => Join::Below(size.size),
        },
        (HOW, FieldValue::Choice { selected: 2, .. }) => Join::Kept,
        (BELOW, FieldValue::Length(v)) if v > 0.0 && v.is_finite() => Join::Below(v),
        _ => return,
    };
    size.joined = Some(next);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_length_is_asked_for_only_where_it_counts() {
        let mut s = LocalSize {
            joined: Some(Join::Together),
            ..LocalSize::of(2.5)
        };
        let count = |s: &LocalSize| {
            let mut out = Vec::new();
            rows(s.joined.unwrap(), &mut out);
            out.len()
        };
        assert_eq!(count(&s), 1);
        let choose = |selected| FieldValue::Choice {
            options: WAYS,
            selected,
        };
        set(&mut s, HOW, choose(1));
        assert_eq!((s.joined, count(&s)), (Some(Join::Below(2.5)), 2));
        set(&mut s, BELOW, FieldValue::Length(0.4));
        set(&mut s, BELOW, FieldValue::Length(-1.0));
        assert_eq!(s.joined, Some(Join::Below(0.4)));
        set(&mut s, HOW, choose(2));
        assert_eq!((s.joined, count(&s)), (Some(Join::Kept), 1));
    }
}
