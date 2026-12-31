// SPDX-License-Identifier: AGPL-3.0-or-later
//! Update of a product (docs/design/assembly.md "Update"): the constraints
//! move the components, and what stands is worked out again. Reached as
//! `asm_constraint::update` and `asm_constraint::refresh`.

use crate::asm_constraint::{solve, status, unsatisfied, ConstraintKind, Status};
use crate::asm_flexible::{inner_id, AsBuilt};
use crate::asm_follow::settle::settle;
use crate::product::{ComponentId, Product};
use kangal_kernel::transform::Transform;

/// How often constraints and images may push each other on in one Update.
const FOLLOWING: usize = 3;

/// Works out again how the constraints of the product of `cx` stand.
pub fn refresh(cx: &mut crate::command::Cx) {
    // An active sub-product that is gone (deleted, undone) leaves the
    // product at the top active.
    if let Some(o) = cx.constraints.active {
        let own = cx
            .doc
            .product()
            .and_then(|p| p.component(o))
            .is_some_and(|k| matches!(k.source, crate::product::Source::Component { .. }));
        if !own {
            cx.constraints.active = None;
        }
    }
    if !cx.constraints.conflicts.is_empty()
        && cx
            .doc
            .product()
            .is_none_or(|p| p.constraints != cx.constraints.conflicts_of)
    {
        cx.constraints.conflicts.clear();
        cx.constraints.conflicts_of.clear();
    }
    let status = match (cx.doc.product(), AsBuilt::of(cx)) {
        (Some(p), Some(built)) => {
            let mut s = status(p, &built, &cx.constraints.conflicts);
            if !p.features.is_empty() {
                let done = settle(&mut p.clone(), &cx.constraints.followed, &built);
                s.needs_update |= !done.is_still();
                s.features = done.states;
            }
            s
        }
        _ => Status::default(),
    };
    cx.constraints.status = status;
}

/// Update of a product: the constraints move the components (one undo
/// step; none when nothing moves). `Err`: they cannot all hold; nothing
/// moved and the constraints involved are marked conflicting.
pub fn update(cx: &mut crate::command::Cx) -> Result<bool, &'static str> {
    let (Some(p), Some(built)) = (cx.doc.product(), AsBuilt::of(cx)) else {
        return Ok(false);
    };
    // The deepest sub-products first: a sub-product moves as one at the
    // level above, so its own constraints are settled before.
    let mut to = restored(p);
    to.restore_grounded(built.inner);
    // Rows and twins first: what they make can be what a constraint holds.
    let followed = &cx.constraints.followed;
    let rows = settle(&mut to, followed, &built);
    let mut failed = Vec::new();
    for owner in p.owners() {
        match solve(&to, &built, None, owner) {
            Ok(list) => to.place_solved(owner, built.inner, &list),
            Err(ids) => failed.extend(ids),
        }
    }
    // The originals may have moved. An image that a constraint stands on moves
    // that one's other component at the next round.
    for _ in 0..FOLLOWING {
        if !failed.is_empty() || settle(&mut to, followed, &built).is_still() {
            break;
        }
        for owner in to.owners() {
            match solve(&to, &built, None, owner) {
                Ok(list) => to.place_solved(owner, built.inner, &list),
                Err(ids) => failed.extend(ids),
            }
        }
    }
    match failed.is_empty().then_some(()).ok_or(failed) {
        Ok(()) => {
            let changed: Vec<(ComponentId, Transform)> = to
                .all()
                .into_iter()
                .flat_map(|c| {
                    let inside = c.inner.iter().map(|m| inner_id(c.id, m.component));
                    std::iter::once(c.id).chain(inside)
                })
                .filter_map(|c| Some((c, to.world(c)?)))
                .filter(|(c, t)| {
                    p.world(*c).is_none_or(|now| {
                        !(now.rot.abs_diff_eq(t.rot, 1e-12)
                            && now.translation.abs_diff_eq(t.translation, 1e-9))
                    })
                })
                .collect();
            cx.constraints.conflicts.clear();
            cx.constraints.conflicts_of.clear();
            let moved = rows.restructured || !changed.is_empty();
            if rows.restructured {
                cx.doc.checkpoint();
                if let Some(p) = cx.doc.product_mut() {
                    *p = to;
                }
            } else if !changed.is_empty() {
                cx.doc.checkpoint();
                if let Some(p) = cx.doc.product_mut() {
                    for (c, t) in &changed {
                        p.set_world(*c, t);
                    }
                }
            }
            refresh(cx);
            // The solve said every constraint holds; the view says so too,
            // or Update says which ones do not and by how much, never
            // leaving a gap unsaid.
            let gaps = unsatisfied(cx);
            if !gaps.is_empty() {
                cx.note = Some(("note_asm_unsatisfied", gaps));
                return Err("err_asm_update_unsatisfied");
            }
            cx.note = crate::asm_notes::after_update(cx, moved);
            if !rows.lost.is_empty() {
                cx.note = Some(("note_asm_row_lost", rows.lost.join(", ")));
            }
            Ok(moved)
        }
        Err(ids) => {
            cx.constraints.conflicts = ids;
            cx.constraints.conflicts_of = p.constraints.clone();
            refresh(cx);
            cx.note = crate::asm_notes::after_conflict(cx);
            Err("err_asm_update_conflict")
        }
    }
}

/// `p` with each component that a Fix in space holds back where the Fix
/// wants it (the component at the top that holds it moves).
fn restored(p: &Product) -> Product {
    let mut q = p.clone();
    let fixes: Vec<(ComponentId, Option<ComponentId>)> = p
        .constraints
        .iter()
        .filter_map(|k| match k.kind {
            ConstraintKind::Fix { component, .. } => Some((component, k.owner)),
            _ => None,
        })
        .collect();
    for (c, owner) in fixes {
        let Some(want) = q.fix_moved(c) else {
            continue;
        };
        let Some(top) = q.child_in(owner, c) else {
            continue;
        };
        let (Some(now), Some(top_now)) = (q.world(c), q.world(top)) else {
            continue;
        };
        let rel = now.then(&top_now.inverse());
        q.set_world(top, &rel.inverse().then(&want));
    }
    q
}
