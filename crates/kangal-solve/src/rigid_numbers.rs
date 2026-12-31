// SPDX-License-Identifier: AGPL-3.0-or-later
//! The numbers a relation between bodies is made of, one after the other: what two
//! states of a design differ in is put between them, or beyond, number by number
//! (rigid_chain.rs).

use crate::rigid::{Relation, V3};

fn put<'a>(out: &mut Vec<&'a mut f64>, v: &'a mut V3) {
    out.extend(v.iter_mut());
}

/// Every place, direction and value of `r`. The coordinates of joints have none: no
/// size of a part is in them.
pub(crate) fn numbers(r: &mut Relation) -> Vec<&mut f64> {
    let mut out = Vec::new();
    match r {
        Relation::PointPoint { a, b } => {
            put(&mut out, &mut a.1);
            put(&mut out, &mut b.1);
        }
        Relation::PointLine { a, b } => {
            put(&mut out, &mut a.1);
            put(&mut out, &mut b.1);
            put(&mut out, &mut b.2);
        }
        Relation::PointPlane { a, b, d } | Relation::LineDistance { a, b, d } => {
            put(&mut out, &mut a.1);
            put(&mut out, &mut b.1);
            put(&mut out, &mut b.2);
            out.push(d);
        }
        Relation::Parallel { a, b, .. } => {
            put(&mut out, &mut a.1);
            put(&mut out, &mut b.1);
        }
        Relation::Cosine { a, b, cos } => {
            put(&mut out, &mut a.1);
            put(&mut out, &mut b.1);
            out.push(cos);
        }
        Relation::Turned { a, b, axis, angle } => {
            put(&mut out, &mut a.1);
            put(&mut out, &mut b.1);
            put(&mut out, axis);
            out.push(angle);
        }
        Relation::Untwisted { a, b } => {
            put(&mut out, &mut a.1);
            put(&mut out, &mut a.2);
            put(&mut out, &mut b.1);
            put(&mut out, &mut b.2);
        }
        // The numbers of a curve are not in its relation: see `alike`.
        Relation::Linked(_) | Relation::Curved(_) => {}
    }
    out
}

/// Do both ask the same of the same bodies, with other numbers? Of curves nobody knows here.
pub(crate) fn alike(a: &Relation, b: &Relation) -> bool {
    if matches!(a, Relation::Curved(_)) {
        return false;
    }
    let (mut a, mut b) = (*a, *b);
    let bare = |r: &mut Relation| numbers(r).into_iter().for_each(|v| *v = 0.0);
    bare(&mut a);
    bare(&mut b);
    a == b
}
