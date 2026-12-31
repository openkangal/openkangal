// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where the large systems of a study were solved and how long it took, for
//! the remarks of its result: once before the study, once after it, on the
//! thread that computes it. Design: `docs/design/card.md`, "Told"; what was
//! solved at once is counted too (`docs/design/told-before.md`).
//! Where the large systems of a study were solved and how long it took, and
//! which of its meshes are not exact, for the remarks of its result: once before the study, once after it, on the
//! thread that computes it. Design: `docs/design/card.md`, "Told".

use crate::Meshed;
use kangal_linsolve::place::log;
use std::cell::RefCell;

thread_local! {
    static ROUGH: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

pub use kangal_linsolve::made::{take as factors, Made};

/// Forgets what was solved before.
pub fn begin() {
    log::take();
    factors();
    ROUGH.set(Vec::new());
}

/// Remembers `mesh` when it follows its part only nearly.
pub fn meshed(mesh: &Meshed) {
    let Some(why) = mesh.rough() else { return };
    ROUGH.with_borrow_mut(|all| {
        if !all.iter().any(|n| n == why) {
            all.push(why.to_owned());
        }
    });
}

/// A line for each place where systems were solved by iteration since
/// [`begin`], after one for each mesh that is not exact.
pub fn told() -> Vec<String> {
    let mut out = ROUGH.take();
    out.extend(log::told(&log::take()));
    out
}
