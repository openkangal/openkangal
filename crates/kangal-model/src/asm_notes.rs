// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the constraints of a product say in words (docs/design/assembly.md
//! "Update"): the notes of the status bar after a constraint is made and
//! after an Update, so that a constraint that moves or satisfies nothing
//! always says why.

use crate::asm_constraint::{unsatisfied, Constraint, ConstraintId, ConstraintKind, State};
use crate::asm_flexible::constraint_name;
use crate::command::ModelCx;
use crate::i18n::{tr, Lang};

/// The status bar note after constraint `id` was made or edited: what is
/// left to do for it, or why Update cannot do it. `None`: it holds.
#[doc(hidden)]
pub fn after_made(cx: &dyn ModelCx, id: ConstraintId) -> Option<(&'static str, String)> {
    let p = cx.doc().product()?;
    let k = p.constraint(id)?;
    match cx.constraints().status.state(id)? {
        State::Satisfied | State::Inactive => None,
        State::Broken(why) => Some(("note_asm_broken", named(k, why))),
        State::NotSatisfied | State::Conflicting => {
            let tops: Vec<_> = k
                .components()
                .into_iter()
                .filter_map(|c| p.child_in(k.owner, c))
                .collect();
            let held = !tops.is_empty() && tops.iter().all(|c| p.fixed_in(k.owner, *c));
            let key = if held {
                "note_asm_both_fixed"
            } else {
                "note_asm_made"
            };
            Some((key, k.name.clone()))
        }
    }
}

/// The note after an Update that failed on no constraint: those it could
/// not apply at all with the reason, or that nothing had to move.
pub fn after_update(cx: &dyn ModelCx, moved: bool) -> Option<(&'static str, String)> {
    let p = cx.doc().product()?;
    let broken = broken(cx);
    if !broken.is_empty() {
        return Some(("note_asm_broken", broken));
    }
    if moved {
        return None;
    }
    let holding = p
        .constraints
        .iter()
        .filter(|k| k.active && !matches!(k.kind, ConstraintKind::Fix { .. }))
        .count();
    Some(if holding == 0 {
        ("note_asm_no_constraints", String::new())
    } else {
        ("note_asm_nothing_moved", holding.to_string())
    })
}

/// The note after an Update that found the constraints cannot all hold:
/// those in conflict with their residuals; when the solver blames none,
/// every one that does not hold.
pub fn after_conflict(cx: &dyn ModelCx) -> Option<(&'static str, String)> {
    let p = cx.doc().product()?;
    let status = &cx.constraints().status;
    let list: Vec<String> = cx
        .constraints()
        .conflicts
        .iter()
        .filter_map(|id| {
            let name = constraint_name(p, &cx.constraints().inner, *id)?;
            Some(match status.residual(*id) {
                Some(r) => format!("{name} ({r:.6})"),
                None => name,
            })
        })
        .collect();
    let text = if list.is_empty() {
        unsatisfied(cx)
    } else {
        list.join(", ")
    };
    (!text.is_empty()).then_some(("note_asm_conflict", text))
}

/// The broken constraints with why each is: `Contact.1 (an element it
/// refers to is gone)`.
fn broken(cx: &dyn ModelCx) -> String {
    let Some(p) = cx.doc().product() else {
        return String::new();
    };
    p.constraints
        .iter()
        .filter_map(|k| match cx.constraints().status.state(k.id) {
            Some(State::Broken(why)) => Some(named(k, why)),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// UI texts are English only for now (the note is one text of the
/// session, which has the language).
fn named(k: &Constraint, why: &'static str) -> String {
    format!("{} ({})", k.name, tr(Lang::En, why).trim_end_matches('.'))
}
