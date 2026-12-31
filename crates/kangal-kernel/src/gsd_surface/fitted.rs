// SPDX-License-Identifier: AGPL-3.0-or-later
//! A sheet of patches through a surface given row by row
//! (docs/design/gsd-depth.md §1). Every patch is the cubic through a grid of
//! points of the target; the grid is doubled where the patch strays from
//! the target between its nodes. Neighbouring patches share their nodes, so
//! their common side is one curve.

use super::options::{node_grid, FIT_TOLERANCE};
use super::{grid_sheet, SurfError};
use crate::brep::Solid;
use crate::bspline::{BsplineCurve, BsplineSurface, PatchSide};
use crate::sew::MERGE_DISTANCE;
use glam::{DVec2, DVec3};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// Intervals per span of a patch to start with, and the most tried.
const FIRST: usize = 8;
const MOST: usize = 128;

/// One row of the target: its point at `u`.
pub(super) type Row<'a> = Rc<dyn Fn(f64) -> DVec3 + 'a>;

/// The curves two opposite sides of the sheet must run along exactly (the
/// first and the last section of a loft).
#[derive(Default)]
pub(super) struct Rims {
    pub start: Vec<BsplineCurve>,
    pub end: Vec<BsplineCurve>,
}

/// What [`fitted_sheet`] is to fit.
pub(super) struct Target<'r, 'a> {
    /// The row at `v`.
    pub row: &'r dyn Fn(f64) -> Result<Row<'a>, SurfError>,
    /// The `u` breaks of every column of patches: its range and the knots of
    /// the rows between, which then are met exactly.
    pub columns: Vec<Vec<f64>>,
    /// The `v` breaks of every row of patches: a patch edge at the first and
    /// the last, a node at each one between.
    pub rows: Vec<Vec<f64>>,
    pub closed_u: bool,
    pub closed_v: bool,
    /// The rows are straight: two points make them.
    pub ruled: bool,
    pub rims: Rims,
}

/// Nodes from `a` to `b`: `n` even steps in every span between the breaks,
/// one more node a tenth of a step inside each end so that the fit leaves
/// its sides in the target's direction.
pub(crate) fn nodes(breaks: &[f64], n: usize) -> Vec<f64> {
    let mut out = vec![breaks[0]];
    for w in breaks.windows(2) {
        for k in 1..=n {
            out.push(w[0] + (w[1] - w[0]) * k as f64 / n as f64);
        }
    }
    let m = out.len();
    let (first, last) = (out[1] - out[0], out[m - 1] - out[m - 2]);
    out.insert(m - 1, breaks[breaks.len() - 1] - 0.1 * last);
    out.insert(1, breaks[0] + 0.1 * first);
    out
}

/// The sheet through the target, or the reason it cannot be fitted.
pub(super) fn fitted_sheet(target: &Target<'_, '_>) -> Result<Solid, SurfError> {
    let (nc, nr) = (target.columns.len(), target.rows.len());
    // Per span between two breaks; many spans need few each.
    let spans = |b: &Vec<f64>, n: usize| n.div_ceil(b.len() - 1);
    let mut cu: Vec<usize> = target.columns.iter().map(|b| spans(b, FIRST)).collect();
    let most: Vec<usize> = target.columns.iter().map(|b| spans(b, MOST)).collect();
    let mut cv: Vec<usize> = target
        .rows
        .iter()
        .map(|b| spans(b, 2 * FIRST).clamp(2, FIRST))
        .collect();
    let cache: RefCell<HashMap<u64, Row<'_>>> = RefCell::new(HashMap::new());
    let row = |v: f64| -> Result<Row<'_>, SurfError> {
        if let Some(r) = cache.borrow().get(&v.to_bits()) {
            return Ok(r.clone());
        }
        let r = (target.row)(v)?;
        cache.borrow_mut().insert(v.to_bits(), r.clone());
        Ok(r)
    };
    let u_nodes = |c: usize, n: usize| -> Vec<f64> {
        if target.ruled {
            let b = &target.columns[c];
            vec![b[0], b[b.len() - 1]]
        } else {
            nodes(&target.columns[c], n)
        }
    };
    let mut made: HashMap<(usize, usize), (usize, usize, BsplineSurface)> = HashMap::new();
    // How far the first and the last row are from the target's at the last try.
    let mut rim_off = vec![[0.0f64; 2]; nc];
    loop {
        let (mut nu, mut nv) = (cu.clone(), cv.clone());
        let mut left: f64 = 0.0;
        for r in 0..nr {
            for c in 0..nc {
                let (us, vs) = (u_nodes(c, cu[c]), nodes(&target.rows[r], cv[r]));
                let rows = vs.iter().map(|&v| row(v)).collect::<Result<Vec<_>, _>>()?;
                let at = |u: f64, v: f64| {
                    let k = vs.partition_point(|&x| x < v).min(vs.len() - 1);
                    rows[k](u)
                };
                let patch = match made.remove(&(r, c)) {
                    Some((a, b, p)) if (a, b) == (cu[c], cv[r]) => p,
                    _ => {
                        let p = node_grid(&at, &us, &vs)?;
                        if p.points().iter().any(|q| !q.is_finite()) {
                            return Err(SurfError::Degenerate);
                        }
                        p
                    }
                };
                let mut stray_u: f64 = 0.0;
                if !target.ruled {
                    for v in thinned(&vs) {
                        let line = row(v)?;
                        let off = us
                            .windows(2)
                            .map(|w| 0.5 * (w[0] + w[1]))
                            .map(|u| patch.eval(DVec2::new(u, v)).distance(line(u)))
                            .fold(0.0, f64::max);
                        stray_u = stray_u.max(off);
                        if r == 0 && v == vs[0] {
                            rim_off[c][0] = off;
                        }
                        if r == nr - 1 && v == vs[vs.len() - 1] {
                            rim_off[c][1] = off;
                        }
                    }
                }
                let mut stray_v: f64 = 0.0;
                let across = thinned(&us);
                for w in vs.windows(2) {
                    let v = 0.5 * (w[0] + w[1]);
                    let line = row(v)?;
                    for &u in &across {
                        stray_v = stray_v.max(patch.eval(DVec2::new(u, v)).distance(line(u)));
                    }
                }
                if stray_u > FIT_TOLERANCE {
                    nu[c] = nu[c].max(2 * cu[c]).min(most[c]);
                }
                if stray_v > FIT_TOLERANCE {
                    nv[r] = nv[r].max(2 * cv[r]).min(MOST);
                }
                left = left.max(stray_u).max(stray_v);
                made.insert((r, c), (cu[c], cv[r], patch));
            }
        }
        if nu == cu && nv == cv {
            if left > MERGE_DISTANCE {
                return Err(SurfError::NotFitted { deviation: left });
            }
            break;
        }
        (cu, cv) = (nu, nv);
    }
    let mut grid = Vec::with_capacity(nr);
    for r in 0..nr {
        let mut patches = Vec::with_capacity(nc);
        for c in 0..nc {
            let (_, _, p) = made.remove(&(r, c)).ok_or(SurfError::Degenerate)?;
            patches.push(p);
        }
        grid.push(patches);
    }
    if !target.closed_v {
        for (k, end, rim) in [
            (0, false, &target.rims.start),
            (nr - 1, true, &target.rims.end),
        ] {
            for (p, off) in grid[k].iter_mut().zip(&rim_off) {
                if !target.ruled && off[usize::from(end)] <= crate::bspline::SNAP_TOLERANCE {
                    continue;
                }
                *p = onto(p, PatchSide { dir: 1, end }, rim);
            }
        }
    }
    grid_sheet(&grid, target.closed_u, target.closed_v)
}

/// `p` with its side `side` moved onto the nearest of `curves`, when it can
/// follow them.
pub(super) fn onto(p: &BsplineSurface, side: PatchSide, curves: &[BsplineCurve]) -> BsplineSurface {
    if curves.is_empty() {
        return p.clone();
    }
    let nearest = |q: DVec3| {
        curves
            .iter()
            .map(|c| c.closest(q).1)
            .min_by(|a, b| a.distance(q).total_cmp(&b.distance(q)))
            .unwrap_or(q)
    };
    p.snap_side_near(side, &nearest, FIT_TOLERANCE)
        .map_or_else(|| p.clone(), |s| s.surface)
}

/// About nine of the nodes, both ends among them.
fn thinned(nodes: &[f64]) -> Vec<f64> {
    let n = nodes.len();
    let step = (n / 8).max(1);
    let mut out: Vec<f64> = nodes.iter().copied().step_by(step).collect();
    if (n - 1) % step != 0 {
        out.push(nodes[n - 1]);
    }
    out
}
