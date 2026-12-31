// SPDX-License-Identifier: AGPL-3.0-or-later
//! The B-spline forms of a mapped edge and a mapped face, made finer only
//! where they stray (docs/design/surface-options.md §20). A map that follows
//! a curve changes its bend at the knots of that curve: a grid halved
//! everywhere would need thousands of lines for a few such places.

use super::fit::{edge_breaks, grid, nodes, through, Area, FIRST, FIT, MOST};
use super::DeformError;
use crate::brep::Edge;
use crate::bspline::{BsplineCurve, BsplineSurface};
use crate::surface::Surface;
use glam::{DVec2, DVec3};
use std::cell::RefCell;
use std::collections::HashMap;

/// A span may be this many times as long as the one beside it: the cubic
/// through nodes that jump in distance swings.
const GRADE: f64 = 4.0;

/// Places the other direction is looked at while one is made finer.
const ACROSS: usize = 12;

/// `at` with the spans `bad` halved, and those that are then too long beside
/// a neighbour.
fn halved(at: &[f64], bad: &[bool]) -> Vec<f64> {
    let mut split = bad.to_vec();
    loop {
        let width = |k: usize| (at[k + 1] - at[k]) * if split[k] { 0.5 } else { 1.0 };
        let long = (0..split.len()).find(|&k| {
            let beside = [k.checked_sub(1), (k + 1 < split.len()).then_some(k + 1)];
            !split[k]
                && beside
                    .into_iter()
                    .flatten()
                    .any(|j| width(k) > GRADE * width(j) * (1.0 + 1e-9))
        });
        match long {
            Some(k) => split[k] = true,
            None => break,
        }
    }
    let mut out = vec![at[0]];
    for (k, w) in at.windows(2).enumerate() {
        if split[k] {
            out.push(0.5 * (w[0] + w[1]));
        }
        out.push(w[1]);
    }
    out
}

pub(super) fn edge(e: &Edge, map: &dyn Fn(DVec3) -> DVec3) -> Result<BsplineCurve, DeformError> {
    let mut at = nodes(&edge_breaks(e), FIRST);
    loop {
        let points: Vec<DVec3> = at.iter().map(|t| map(e.eval(*t))).collect();
        let made = through(&points, &at, e.is_closed())?;
        let off: Vec<f64> = at
            .windows(2)
            .map(|w| {
                let t = 0.5 * (w[0] + w[1]);
                made.eval(t).distance(map(e.eval(t)))
            })
            .collect();
        let deviation = off.iter().copied().fold(0.0, f64::max);
        if deviation <= FIT {
            return Ok(made);
        }
        if at.len() > 2 * MOST || !deviation.is_finite() {
            return Err(DeformError::NotFitted { deviation });
        }
        let bad: Vec<bool> = off.iter().map(|d| *d > FIT).collect();
        at = halved(&at, &bad);
    }
}

pub(super) fn surface(
    s: &Surface,
    area: &Area,
    map: &dyn Fn(DVec3) -> DVec3,
) -> Result<BsplineSurface, DeformError> {
    let at = [0, 1].map(|dir| nodes(&area.breaks[dir], FIRST));
    surface_by(&|uv| map(s.eval(uv)), at, area.round)
}

/// The surface that has the places `map` gives over the nodes `at` to begin
/// with.
pub(super) fn surface_by(
    map: &dyn Fn(DVec2) -> DVec3,
    mut at: [Vec<f64>; 2],
    round: [bool; 2],
) -> Result<BsplineSurface, DeformError> {
    // The nodes stay when others come between them.
    let known: RefCell<HashMap<[u64; 2], DVec3>> = RefCell::default();
    let f = |uv: DVec2| {
        let key = [uv.x.to_bits(), uv.y.to_bits()];
        if let Some(p) = known.borrow().get(&key) {
            return *p;
        }
        let p = map(uv);
        known.borrow_mut().insert(key, p);
        p
    };
    loop {
        let made = grid(&f, &at[0], &at[1], round)?;
        let mut deviation: f64 = 0.0;
        let mut bad = [Vec::new(), Vec::new()];
        for dir in 0..2 {
            let other = &at[1 - dir];
            let step = (other.len() / ACROSS).max(1);
            for span in at[dir].windows(2) {
                let t = 0.5 * (span[0] + span[1]);
                let off = (other.iter().step_by(step))
                    .map(|&o| {
                        let uv = if dir == 0 {
                            DVec2::new(t, o)
                        } else {
                            DVec2::new(o, t)
                        };
                        made.eval(uv).distance(f(uv))
                    })
                    .fold(0.0, f64::max);
                deviation = deviation.max(off);
                // The two add up between the nodes of both.
                bad[dir].push(off > 0.5 * FIT);
            }
        }
        if deviation <= 0.5 * FIT {
            return Ok(made);
        }
        if !deviation.is_finite() {
            return Err(DeformError::NotFitted { deviation });
        }
        for dir in 0..2 {
            if bad[dir].contains(&true) {
                at[dir] = halved(&at[dir], &bad[dir]);
            }
        }
        if at.iter().any(|a| a.len() > MOST) {
            return Err(DeformError::NotFitted { deviation });
        }
    }
}
