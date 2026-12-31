// SPDX-License-Identifier: AGPL-3.0-or-later
//! A sheet between two curves that can be laid flat without stretching: a
//! chute, a transition of a duct, a hull plate (docs/design/ducts-and-edits.md
//! §1). Smooth: cones, flat parts and the bent parts between them, each a face
//! of its own. Folded: flat pieces with straight folds.

mod course;
mod sheet;
pub(crate) mod side;
#[cfg(test)]
mod tests;

use crate::brep::Solid;
use crate::gsd_surface::{Chain, SurfError};
use course::{Pair, Rung};
use side::Side;

/// The plane may turn by this along a line (radians): 0.01 degrees.
const TURN: f64 = 0.01 * std::f64::consts::PI / 180.0;
/// The most flat pieces of a folded sheet.
pub const MOST_PIECES: usize = 500;

/// What is made between the curves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unrolled {
    /// Bent without a crease.
    Smooth,
    /// Flat pieces; so many lines share out what bends.
    Folded(usize),
}

/// The sheet.
#[derive(Clone, Debug)]
pub struct UnrolledSheet {
    pub sheet: Solid,
    /// The largest angle (radians) the touching plane turns by along a line,
    /// of a smooth one.
    pub turn: f64,
    /// The angles of the folds, of a folded one, in their order.
    pub folds: Vec<f64>,
}

/// The sheet between `a` and `b`, both open or both closed.
pub fn unrolled(a: &Chain, b: &Chain, how: Unrolled) -> Result<UnrolledSheet, SurfError> {
    crate::diag::refused(module_path!(), "unrolled", unrolled_in(a, b, how))
}

fn unrolled_in(a: &Chain, b: &Chain, how: Unrolled) -> Result<UnrolledSheet, SurfError> {
    if a.closed != b.closed {
        return Err(SurfError::OpenAndClosed);
    }
    let b = &if against(a, b) {
        b.reversed()
    } else {
        b.clone()
    };
    let (first, mut second) = (Side::new(a)?, Side::new(b)?);
    let found = paired(&first, &mut second);
    let pair = Pair {
        a: &first,
        b: &second,
    };
    match how {
        Unrolled::Smooth => {
            let course = found.ok_or(SurfError::NoRulings)?;
            let runs = pair.runs(&course).ok_or(SurfError::NoRulings)?;
            sheet::smooth(&pair, &runs)
        }
        Unrolled::Folded(pieces) => {
            if !(1..=MOST_PIECES).contains(&pieces) {
                return Err(SurfError::Pieces);
            }
            let runs = found.and_then(|c| pair.runs(&c));
            sheet::folded(&pair, runs.as_deref(), pieces)
        }
    }
}

/// Does `b` run against `a`?
fn against(a: &Chain, b: &Chain) -> bool {
    if a.closed {
        return a.area().dot(b.area()) < 0.0;
    }
    let along = a.start().distance(b.start()) + a.end().distance(b.end());
    let across = a.start().distance(b.end()) + a.end().distance(b.start());
    across < along
}

/// The pairing; a closed `b` is begun where it is best.
fn paired(a: &Side, b: &mut Side) -> Option<Vec<Rung>> {
    if !a.closed {
        return Pair { a, b }.course().map(|c| c.0);
    }
    let starts = Pair { a, b }.starts();
    let mut best: Option<(f64, f64, Vec<Rung>)> = None;
    for t in &starts {
        b.shift = *t;
        if let Some((course, cost)) = (Pair { a, b: &*b }).course() {
            if best.as_ref().is_none_or(|x| cost < x.0) {
                best = Some((cost, *t, course));
            }
        }
    }
    match best {
        Some((_, t, course)) => {
            b.shift = t;
            Some(course)
        }
        None => {
            // For a folded one: begun beside the start of the first.
            let p = a.at(0.0).0;
            b.shift = 0.0;
            let at = |k: usize| k as f64 / 512.0;
            let near = (0..512).min_by(|i, j| {
                let far = |k: usize| b.at(at(k)).0.distance(p);
                far(*i).total_cmp(&far(*j))
            });
            b.shift = near.map_or(0.0, at);
            None
        }
    }
}
