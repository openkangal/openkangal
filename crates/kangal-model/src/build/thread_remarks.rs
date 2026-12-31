// SPDX-License-Identifier: AGPL-3.0-or-later
//! Threads that no tap cuts in their hole (docs/design/thread-table.md,
//! "A thread belongs to its hole"). The dialogs refuse them; a formula, a
//! parameter or a file may still hold one. The hole is made as it is
//! given and the feature carries a warning.

use super::Build;
use crate::body::Failure;
use crate::doc::{Document, FeatureKind, ThreadStandard};
use crate::thread;

/// Notes such threads on their features. Reads values only, so it is not
/// cached and recomputes no shape.
pub(super) fn note(doc: &Document, out: &mut Build) {
    for f in &doc.state.features {
        let misfit = match &f.kind {
            FeatureKind::Hole(h) => thread::of_hole(h),
            FeatureKind::ThreadTap(_) => out.thread(f.id).filter(|t| t.tap).and_then(|t| {
                thread::in_hole(
                    t.diameter,
                    t.pitch,
                    ThreadStandard::Custom,
                    t.support_diameter,
                )
            }),
            _ => None,
        };
        let Some(misfit) = misfit.filter(|m| m.refused) else {
            continue;
        };
        // What stops the feature itself is said first.
        if out.error(f.id).is_none() {
            out.fail(
                f.id,
                Failure {
                    key: "warn_thread_not_cut",
                    detail: misfit.why.detail,
                },
            );
        }
    }
}
