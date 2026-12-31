// SPDX-License-Identifier: AGPL-3.0-or-later
//! What takes seconds to learn of a shape before it is meshed: about how many
//! elements it will have, and its thinnest wall. Each is worked out once and
//! kept as long as the shape is there, for every window that asks
//! (docs/design/told-before.md, "Beside the window").

use crate::build::{Shape, ShapeMark};
use kangal_analysis::MeshSpec;
use kangal_kernel::interrupt;
use std::cell::Cell;
use std::sync::{Mutex, MutexGuard};

/// Settings whose elements are kept for one shape; the oldest go first.
const SETTINGS: usize = 16;

struct Known {
    of: ShapeMark,
    /// `None`: these settings cannot be estimated.
    elements: Vec<(MeshSpec, Option<usize>)>,
    /// `Some(None)`: looked for, and there is none.
    wall: Option<Option<f64>>,
}

/// Decision: kept for the program and not in a document or a window. A shape
/// never changes once made, so what was worked out of it holds for all who
/// have it; only a mark of it is kept, so nothing lives longer for this.
static KNOWN: Mutex<Vec<Known>> = Mutex::new(Vec::new());

thread_local! {
    static MADE: Cell<usize> = const { Cell::new(0) };
}

/// How often something was worked out on this thread and not only looked up.
pub fn made() -> usize {
    MADE.with(Cell::get)
}

fn all() -> MutexGuard<'static, Vec<Known>> {
    KNOWN.lock().unwrap_or_else(|e| e.into_inner())
}

/// What is known of `shape`, to be added to.
fn of<'k>(all: &'k mut Vec<Known>, shape: &Shape) -> &'k mut Known {
    all.retain(|k| !k.of.is_gone());
    let at = all.iter().position(|k| k.of.is_of(shape));
    let at = at.unwrap_or_else(|| {
        all.push(Known {
            of: shape.mark(),
            elements: Vec::new(),
            wall: None,
        });
        all.len() - 1
    });
    &mut all[at]
}

/// `work` from beginning to end; `None` when it was stopped
/// (`interrupt::stopped` says so then).
fn whole<T>(work: impl FnOnce() -> T) -> Option<T> {
    if interrupt::stopped() {
        return None;
    }
    MADE.with(|m| m.set(m.get() + 1));
    // Decision: a stop leaves the work at once instead of asking it to return:
    // the search for walls has no way to say that it was cut short.
    let done = interrupt::run(interrupt::installed(), work).ok();
    if done.is_none() {
        // Who called may be left the same way.
        interrupt::stopped();
    }
    done
}

/// About how many elements `spec` makes of `shape`; `None` when that cannot be
/// told, or the work was stopped.
pub(crate) fn elements(shape: &Shape, spec: &MeshSpec) -> Option<usize> {
    let same = |k: &&(MeshSpec, Option<usize>)| k.0 == *spec;
    let known = of(&mut all(), shape).elements.iter().find(same).cloned();
    if let Some((_, count)) = known {
        return count;
    }
    // The list is free meanwhile: another window may ask.
    let count = whole(|| kangal_analysis::estimate(&shape.solid, spec).ok())?;
    let mut all = all();
    let kept = &mut of(&mut all, shape).elements;
    if kept.len() >= SETTINGS {
        kept.remove(0);
    }
    kept.push((spec.clone(), count));
    count
}

/// The thinnest wall of `shape`, mm; `None` when it has none, or the work was
/// stopped.
pub(crate) fn smallest_wall(shape: &Shape) -> Option<f64> {
    let known = of(&mut all(), shape).wall;
    if let Some(wall) = known {
        return wall;
    }
    let wall = whole(|| kangal_analysis::smallest_wall(&shape.solid))?;
    of(&mut all(), shape).wall = Some(wall);
    wall
}
