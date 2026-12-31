// SPDX-License-Identifier: AGPL-3.0-or-later
//! "All edges" and "Edges left out" of the dress-ups: every edge of the body
//! but the picked ones (docs/design/fillet.md, "As many as go").

use crate::command::{Field, FieldValue, Pick};
use crate::doc::ChamferObject;
use crate::naming::Meet;

pub const ALL: &str = "f_all_edges";
pub const LEFT_OUT: &str = "f_left_out";

pub fn takes_all(objects: &[ChamferObject]) -> bool {
    objects.contains(&ChamferObject::All)
}

fn is_left_out(object: &ChamferObject) -> bool {
    matches!(object, ChamferObject::Except(_))
}

/// How many objects are picked: neither all edges nor those left out.
pub fn picked(objects: &[ChamferObject]) -> usize {
    let own = |o: &&ChamferObject| !is_left_out(o) && **o != ChamferObject::All;
    objects.iter().filter(own).count()
}

/// The rows: All edges, and how many are left out when any may be.
pub fn rows(objects: &[ChamferObject]) -> Vec<Field> {
    let all = takes_all(objects);
    let mut rows = vec![Field {
        key: ALL,
        value: FieldValue::Bool(all),
    }];
    let left = objects.iter().filter(|o| is_left_out(o)).count();
    if all || left > 0 {
        rows.push(Field {
            key: LEFT_OUT,
            value: FieldValue::Slot {
                filled: (left > 0).then_some(Pick::Several(left)),
                active: false,
            },
        });
    }
    rows
}

/// A row of [`rows`] changed; `false`: it is none of them. A click on the box
/// takes the edges left out in again.
pub fn set(objects: &mut Vec<ChamferObject>, key: &str, value: &FieldValue) -> bool {
    match (key, value) {
        (ALL, FieldValue::Bool(on)) => {
            if *on != takes_all(objects) {
                match on {
                    // Behind the others: made faces are named by their places.
                    true => objects.push(ChamferObject::All),
                    false => objects.retain(|o| *o != ChamferObject::All),
                }
            }
        }
        (LEFT_OUT, FieldValue::Slot { .. }) => objects.retain(|o| !is_left_out(o)),
        _ => return false,
    }
    true
}

/// A click on `edge`: one left out is taken in again; with All edges on, any
/// other is left out. `false`: the click is an ordinary pick.
pub fn pick(objects: &mut Vec<ChamferObject>, edge: &Meet) -> bool {
    let left_out = ChamferObject::Except(edge.clone());
    if let Some(at) = objects.iter().position(|o| *o == left_out) {
        objects.remove(at);
        return true;
    }
    if takes_all(objects) {
        objects.push(left_out);
        return true;
    }
    false
}
