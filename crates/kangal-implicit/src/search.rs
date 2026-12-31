// SPDX-License-Identifier: AGPL-3.0-or-later
//! Octree search for the cells near the surface
//! (docs/design/implicit-core.md §5).
//!
//! A regular grid of cubic cells of the requested size covers the box. The
//! search starts from one octree node holding the whole grid and splits
//! only the nodes whose interval holds both signs, so empty and full
//! regions cost one interval evaluation each. Every node's tape is
//! shortened for its box before its children use it; a surface cell is
//! handed out with the tape shortened for that cell.

use crate::error::MeshError;
use crate::eval::IntervalEval;
use crate::tape::Tape;
use glam::DVec3;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;

/// A flag another thread (or the UI) sets to stop a running search.
#[derive(Clone, Debug, Default)]
pub struct CancelToken(Arc<AtomicBool>);

impl CancelToken {
    pub fn new() -> CancelToken {
        CancelToken::default()
    }

    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

/// The most cells of a grid along one axis (the mesher's vertex keys hold
/// 21 bits per axis).
pub const MAX_DIM: u32 = 1 << 20;

/// The grid a search runs on: cell `(i, j, k)` spans
/// `origin + [i, i+1] × [j, j+1] × [k, k+1] · cell`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    pub origin: DVec3,
    pub cell: f64,
    /// Cells along x, y and z.
    pub dims: [u32; 3],
}

impl Grid {
    /// A grid of cells of size `cell` covering `[lo, hi]` with one spare cell
    /// on every side.
    pub fn around(lo: DVec3, hi: DVec3, cell: f64) -> Result<Grid, MeshError> {
        if !(cell.is_finite() && cell > 0.0) {
            return Err(MeshError::BadValue("cell size"));
        }
        if !(lo.is_finite() && hi.is_finite() && lo.cmplt(hi).all()) {
            return Err(MeshError::BadValue("box"));
        }
        let n = ((hi - lo) / cell).ceil() + DVec3::splat(2.0);
        if n.max_element() > MAX_DIM as f64 {
            return Err(MeshError::BadValue("cell size too small for the box"));
        }
        Ok(Grid {
            origin: lo - DVec3::splat(cell),
            cell,
            dims: [n.x as u32, n.y as u32, n.z as u32],
        })
    }

    /// The corner `(i, j, k)` of the grid.
    pub fn corner(&self, i: [u32; 3]) -> DVec3 {
        self.origin + DVec3::new(i[0] as f64, i[1] as f64, i[2] as f64) * self.cell
    }
}

/// How far a search may go.
#[derive(Clone, Debug)]
pub struct Limits {
    /// Most surface cells before the search gives up.
    pub max_cells: usize,
    /// Most octree nodes (inner ones and cells) evaluated before the search
    /// gives up: bounds the work when interval bounds are loose and few
    /// nodes end as cells.
    pub max_nodes: usize,
    pub cancel: Option<CancelToken>,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits {
            max_cells: 4_000_000,
            max_nodes: 32_000_000,
            cancel: None,
        }
    }
}

/// Counts of a finished search.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SearchStats {
    /// Octree nodes evaluated (intervals).
    pub nodes: usize,
    /// Cells handed out.
    pub cells: usize,
    /// Tapes shortened.
    pub simplified: usize,
}

/// Calls `visit` for every cell of `grid` whose interval holds a sign
/// change, with the tape shortened for that cell, in a fixed order.
pub fn visit_surface_cells(
    tape: &Tape,
    grid: &Grid,
    limits: &Limits,
    visit: &mut dyn FnMut([u32; 3], &Tape) -> Result<(), MeshError>,
) -> Result<SearchStats, MeshError> {
    // A grid may be made by hand: its dimensions are checked here, so a
    // side that has no power of two in `u32` never wraps to zero (which
    // made the loop endless).
    if grid.dims.iter().any(|&d| d == 0 || d > MAX_DIM) {
        return Err(MeshError::BadValue("grid dimensions"));
    }
    if !(grid.cell.is_finite() && grid.cell > 0.0 && grid.origin.is_finite()) {
        return Err(MeshError::BadValue("grid"));
    }
    let side = grid
        .dims
        .iter()
        .copied()
        .max()
        .and_then(u32::checked_next_power_of_two)
        .ok_or(MeshError::BadValue("grid dimensions"))?;
    let mut stats = SearchStats::default();
    let mut ie = IntervalEval::new();
    let root = Arc::new(tape.clone());
    let mut stack: Vec<([u32; 3], u32, Arc<Tape>)> = vec![([0; 3], side, root)];
    while let Some((at, size, tape)) = stack.pop() {
        stats.nodes += 1;
        if stats.nodes > limits.max_nodes {
            return Err(MeshError::TooManyNodes {
                limit: limits.max_nodes,
            });
        }
        if stats.nodes % 1024 == 0 && limits.cancel.as_ref().is_some_and(|c| c.is_cancelled()) {
            return Err(MeshError::Cancelled);
        }
        let lo = grid.corner(at);
        let hi = lo + DVec3::splat(size as f64 * grid.cell);
        let iv = ie.eval(&tape, lo, hi);
        // Inside is `< 0`, outside `>= 0`: no sign change when the whole
        // interval is on one side.
        if iv.lo >= 0.0 || iv.hi < 0.0 {
            continue;
        }
        let short = ie.simplify(&tape);
        if short.is_some() {
            stats.simplified += 1;
        }
        if size == 1 {
            stats.cells += 1;
            if stats.cells > limits.max_cells {
                return Err(MeshError::TooManyCells {
                    limit: limits.max_cells,
                });
            }
            visit(at, short.as_ref().unwrap_or(&tape))?;
            continue;
        }
        let tape = short.map(Arc::new).unwrap_or(tape);
        let h = size / 2;
        // Children pushed in reverse so they pop in x-fastest order.
        for c in (0..8u32).rev() {
            let child = [
                at[0] + (c & 1) * h,
                at[1] + ((c >> 1) & 1) * h,
                at[2] + ((c >> 2) & 1) * h,
            ];
            if (0..3).any(|k| child[k] >= grid.dims[k]) {
                continue;
            }
            stack.push((child, h, tape.clone()));
        }
    }
    Ok(stats)
}

/// The surface cells of `grid`, in search order, and the counts.
pub fn surface_cells(
    tape: &Tape,
    grid: &Grid,
    limits: &Limits,
) -> Result<(Vec<[u32; 3]>, SearchStats), MeshError> {
    let mut cells = Vec::new();
    let stats = visit_surface_cells(tape, grid, limits, &mut |c, _| {
        cells.push(c);
        Ok(())
    })?;
    Ok((cells, stats))
}

/// A surface cell with the tape shortened for it.
pub type SurfaceCell = ([u32; 3], Arc<Tape>);

/// The surface cells of `grid` with their tapes, in the order of
/// [`visit_surface_cells`], found on all cores ([`crate::par`]): the top
/// of the octree is opened level by level until there are enough nodes
/// to share out, each node's subtree is searched on its own, and the
/// results are put back in order. The same cells, tapes and counts as one
/// thread gives (the limits are counted over all threads).
pub fn surface_cells_par(
    tape: &Tape,
    grid: &Grid,
    limits: &Limits,
) -> Result<(Vec<SurfaceCell>, SearchStats), MeshError> {
    if grid.dims.iter().any(|&d| d == 0 || d > MAX_DIM) {
        return Err(MeshError::BadValue("grid dimensions"));
    }
    if !(grid.cell.is_finite() && grid.cell > 0.0 && grid.origin.is_finite()) {
        return Err(MeshError::BadValue("grid"));
    }
    let side = grid
        .dims
        .iter()
        .copied()
        .max()
        .and_then(u32::checked_next_power_of_two)
        .ok_or(MeshError::BadValue("grid dimensions"))?;
    let nodes = AtomicUsize::new(0);
    let cells = AtomicUsize::new(0);
    let simplified = AtomicUsize::new(0);
    // Set by the first worker that fails, so the others stop early.
    let stop = AtomicBool::new(false);
    // One node: `None` when its interval has no sign change, else its
    // shortened tape (and whether it is a cell).
    let open = |ie: &mut IntervalEval,
                at: [u32; 3],
                size: u32,
                tape: &Arc<Tape>|
     -> Result<Option<Arc<Tape>>, MeshError> {
        let n = nodes.fetch_add(1, Ordering::Relaxed) + 1;
        if n > limits.max_nodes {
            return Err(MeshError::TooManyNodes {
                limit: limits.max_nodes,
            });
        }
        if n % 1024 == 0
            && (stop.load(Ordering::Relaxed)
                || limits.cancel.as_ref().is_some_and(|c| c.is_cancelled()))
        {
            return Err(MeshError::Cancelled);
        }
        let lo = grid.corner(at);
        let hi = lo + DVec3::splat(size as f64 * grid.cell);
        let iv = ie.eval(tape, lo, hi);
        if iv.lo >= 0.0 || iv.hi < 0.0 {
            return Ok(None);
        }
        let short = ie.simplify(tape);
        if short.is_some() {
            simplified.fetch_add(1, Ordering::Relaxed);
        }
        if size == 1 && cells.fetch_add(1, Ordering::Relaxed) + 1 > limits.max_cells {
            return Err(MeshError::TooManyCells {
                limit: limits.max_cells,
            });
        }
        Ok(Some(short.map(Arc::new).unwrap_or_else(|| tape.clone())))
    };
    let children = |at: [u32; 3], size: u32| {
        let h = size / 2;
        (0..8u32).filter_map(move |c| {
            let child = [
                at[0] + (c & 1) * h,
                at[1] + ((c >> 1) & 1) * h,
                at[2] + ((c >> 2) & 1) * h,
            ];
            (0..3).all(|k| child[k] < grid.dims[k]).then_some(child)
        })
    };
    // The top of the tree, level by level, in search order: cells found
    // and nodes still to search.
    enum Item {
        Cell(SurfaceCell),
        Node([u32; 3], u32, Arc<Tape>),
    }
    let mut ie = IntervalEval::new();
    let mut front = vec![Item::Node([0; 3], side, Arc::new(tape.clone()))];
    let want = 32 * crate::par::threads();
    while front.len() < want && front.iter().any(|i| matches!(i, Item::Node(..))) {
        let mut next = Vec::with_capacity(front.len() * 8);
        for item in front {
            match item {
                Item::Cell(c) => next.push(Item::Cell(c)),
                Item::Node(at, size, t) => {
                    let Some(t) = open(&mut ie, at, size, &t)? else {
                        continue;
                    };
                    if size == 1 {
                        next.push(Item::Cell((at, t)));
                    } else {
                        next.extend(children(at, size).map(|c| Item::Node(c, size / 2, t.clone())));
                    }
                }
            }
        }
        front = next;
    }
    let parts = crate::par::map(front.len(), IntervalEval::new, |ie, i| {
        let mut out = Vec::new();
        match &front[i] {
            Item::Cell(c) => out.push(c.clone()),
            Item::Node(at, size, t) => {
                let mut stack = vec![(*at, *size, t.clone())];
                while let Some((at, size, t)) = stack.pop() {
                    let t = match open(ie, at, size, &t) {
                        Ok(Some(t)) => t,
                        Ok(None) => continue,
                        Err(e) => {
                            stop.store(true, Ordering::Relaxed);
                            return Err(e);
                        }
                    };
                    if size == 1 {
                        out.push((at, t));
                        continue;
                    }
                    // Reversed, so they pop in x-fastest order.
                    let kids: Vec<[u32; 3]> = children(at, size).collect();
                    for c in kids.into_iter().rev() {
                        stack.push((c, size / 2, t.clone()));
                    }
                }
            }
        }
        Ok(out)
    });
    // The first failure that is not another worker stopping.
    let mut all = Vec::new();
    let mut failed = None;
    for p in parts {
        match p {
            Ok(cells) => all.extend(cells),
            Err(MeshError::Cancelled) => failed = failed.or(Some(MeshError::Cancelled)),
            Err(e) => {
                failed = Some(e);
                break;
            }
        }
    }
    if let Some(e) = failed {
        return Err(e);
    }
    let stats = SearchStats {
        nodes: nodes.into_inner(),
        cells: all.len(),
        simplified: simplified.into_inner(),
    };
    Ok((all, stats))
}
