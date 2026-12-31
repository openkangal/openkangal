// SPDX-License-Identifier: AGPL-3.0-or-later
//! A patch through scattered points (docs/design/surface-fitting.md §9): in
//! turn the best patch for the parameters the points have, and new parameters
//! at the feet of the points on it. Where the points leave more than their
//! noise, the patch gets more spans.

mod map;
mod pull;
mod solve;
#[cfg(test)]
mod tests;

pub use map::FlatMap;
pub use pull::{pull_to_points, PullOptions, Pulled};

use super::{BsplineError, BsplineSurface, KnotSpace, SurfaceError};
use crate::parallel;
use glam::{DVec2, DVec3};

/// How the patch is to be.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScatterOptions {
    pub degree: usize,
    /// Spans to begin with, along the longer side and across it.
    pub spans: [usize; 2],
    /// The weight of the bending beside that of the distances. Above 0: it alone
    /// leads the patch over places without points.
    pub smooth: f64,
    /// The scatter of the points about their surface, mm.
    pub noise: f64,
    /// A span whose points lie no farther than this, or half of it in the
    /// root mean square, is near enough, mm; 0: down to the noise.
    pub tolerance: f64,
    /// Add spans where the points ask for them.
    pub refine: bool,
}

#[derive(Clone, Debug)]
pub struct Scattered {
    pub surface: BsplineSurface,
    /// Of every point, and its distance.
    pub params: Vec<DVec2>,
    pub distances: Vec<f64>,
    pub rms: f64,
    pub largest: f64,
    /// Places in the parameters where the patch is not near enough and gets no
    /// more spans: too few points, or too many spans already.
    pub open: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ScatterError {
    /// Fewer than four points for each coefficient.
    TooFew {
        points: usize,
        coefficients: usize,
    },
    /// The patch folds over itself where the points are.
    Folded,
    Stopped,
    Solve(BsplineError),
    Surface(SurfaceError),
}

impl std::fmt::Display for ScatterError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ScatterError::TooFew {
                points,
                coefficients,
            } => write!(f, "{points} points for {coefficients} control points"),
            ScatterError::Folded => write!(f, "the patch folds over itself"),
            ScatterError::Stopped => write!(f, "stopped"),
            ScatterError::Solve(e) => e.fmt(f),
            ScatterError::Surface(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for ScatterError {}

/// Points for each coefficient, at least.
const EACH: usize = 4;
/// Rounds of patch and feet between two refinements, and refinements.
const ROUNDS: usize = 8;
const FINER: usize = 12;
/// A span with more than this many times the noise in it is too coarse.
const OVER: f64 = 1.5;
/// Control points at most.
const MOST: usize = 4000;

/// Moves `t` to the foot of `y`: a few steps in the tangent plane, not over the
/// border.
fn foot(s: &BsplineSurface, y: DVec3, mut t: DVec2) -> DVec2 {
    let [u, v] = s.domain();
    let (lo, hi) = (DVec2::new(u[0], v[0]), DVec2::new(u[1], v[1]));
    for _ in 0..4 {
        let [at, su, sv] = s.ders(t);
        let e = at - y;
        let (a, b, c) = (su.dot(su), su.dot(sv), sv.dot(sv));
        let (f, g) = (su.dot(e), sv.dot(e));
        let det = a * c - b * b;
        if det <= 1e-12 * a * c || !det.is_normal() {
            break;
        }
        let step = DVec2::new(b * g - c * f, b * f - a * g) / det;
        t = (t + step).clamp(lo, hi);
    }
    t
}

struct Work<'a> {
    points: &'a [DVec3],
    params: Vec<DVec2>,
    distances: Vec<f64>,
    sides: DVec2,
    options: &'a ScatterOptions,
}

impl Work<'_> {
    /// Is the point's foot on the border, so that it says nothing of the inside?
    fn is_beside(&self, k: usize) -> bool {
        let t = self.params[k];
        t.min_element() <= 0.0 || t.max_element() >= 1.0
    }

    fn patch(&self, spaces: &[KnotSpace; 2]) -> Result<BsplineSurface, ScatterError> {
        let inner = (0..self.points.len()).filter(|k| !self.is_beside(*k));
        let (points, params): (Vec<DVec3>, Vec<DVec2>) =
            inner.map(|k| (self.points[k], self.params[k])).unzip();
        let coefficients = spaces[0].count() * spaces[1].count();
        if points.len() < EACH * coefficients {
            return Err(ScatterError::TooFew {
                points: points.len(),
                coefficients,
            });
        }
        let net = solve::solve(spaces, &points, &params, self.sides, self.options.smooth)
            .map_err(ScatterError::Solve)?;
        let own = |f: fn(&KnotSpace) -> usize| [f(&spaces[0]), f(&spaces[1])];
        BsplineSurface::new(
            own(KnotSpace::degree),
            [spaces[0].knots(), spaces[1].knots()],
            own(KnotSpace::count),
            net,
            None,
        )
        .map_err(ScatterError::Surface)
    }

    /// New feet of all points; the root mean square of their distances.
    fn feet(&mut self, s: &BsplineSurface) -> f64 {
        const SHARE: usize = 256;
        let n = self.points.len();
        let (points, params) = (self.points, &self.params);
        let share = |k: usize| {
            let own = k * SHARE..n.min((k + 1) * SHARE);
            own.map(|k| {
                let t = foot(s, points[k], params[k]);
                (t, s.eval(t).distance(points[k]))
            })
            .collect::<Vec<_>>()
        };
        let found = parallel::map_if(n > 4 * SHARE, n.div_ceil(SHARE), share).concat();
        (self.params, self.distances) = found.into_iter().unzip();
        let (mut sum, mut count) = (0.0, 0usize);
        for (k, d) in self.distances.iter().enumerate() {
            if !self.is_beside(k) {
                sum += d * d;
                count += 1;
            }
        }
        (sum / count.max(1) as f64).sqrt()
    }

    /// Patch and feet in turn until they rest.
    fn settle(&mut self, spaces: &[KnotSpace; 2]) -> Result<(BsplineSurface, f64), ScatterError> {
        let mut before = f64::INFINITY;
        let mut round = 0;
        loop {
            if crate::interrupt::stopped() {
                return Err(ScatterError::Stopped);
            }
            let surface = self.patch(spaces)?;
            let rms = self.feet(&surface);
            self.sides = sides(&surface);
            round += 1;
            if round >= ROUNDS || (before - rms).abs() <= 0.01 * rms || rms < 1e-12 {
                return Ok((surface, rms));
            }
            before = rms;
        }
    }

    /// The breaks to add in both directions, and the coarse places that can get
    /// none.
    fn finer(&self, s: &BsplineSurface, spaces: &[KnotSpace; 2]) -> ([Vec<f64>; 2], usize) {
        let [mu, mv] = [0, 1].map(|d| spaces[d].breaks().len() - 1);
        let mut cells: Vec<Vec<usize>> = vec![Vec::new(); mu * mv];
        for (k, t) in self.params.iter().enumerate() {
            if !self.is_beside(k) {
                cells[spaces[0].span_of(t.x) * mv + spaces[1].span_of(t.y)].push(k);
            }
        }
        let mut halved = [vec![false; mu], vec![false; mv]];
        let mut open = 0;
        for (cell, own) in cells.iter().enumerate() {
            let mean = own.iter().map(|k| self.distances[*k].powi(2)).sum::<f64>();
            let rms = (mean / own.len().max(1) as f64).sqrt();
            let far = own.iter().map(|k| self.distances[*k]).fold(0.0, f64::max);
            let typed = self.options.tolerance;
            let is_good = if typed > 0.0 {
                far <= typed || rms <= 0.5 * typed
            } else {
                rms <= (OVER * self.options.noise).max(1e-5 * self.sides.length())
            };
            if is_good {
                continue;
            }
            // A halved span has twice the coefficients.
            if own.len() <= 2 * EACH {
                open += 1;
                continue;
            }
            let (i, j) = (cell / mv, cell % mv);
            let changes = [0, 1].map(|d| self.sign_changes(s, own, d));
            if changes[0] <= changes[1] {
                halved[0][i] = true;
            } else {
                halved[1][j] = true;
            }
        }
        let middles = [0, 1].map(|d| {
            let own = spaces[d].breaks().windows(2).zip(&halved[d]);
            own.filter(|(_, is_halved)| **is_halved)
                .map(|(w, _)| 0.5 * (w[0] + w[1]))
                .collect::<Vec<f64>>()
        });
        (middles, open)
    }

    /// How often the points change over to the other side of the patch along
    /// direction `d`: seldom when the patch is too stiff that way.
    fn sign_changes(&self, s: &BsplineSurface, own: &[usize], d: usize) -> usize {
        let mut sorted = own.to_vec();
        sorted.sort_by(|a, b| self.params[*a][d].total_cmp(&self.params[*b][d]));
        let side = |k: &usize| {
            let t = self.params[*k];
            (self.points[*k] - s.eval(t)).dot(s.normal(t)) >= 0.0
        };
        let sides: Vec<bool> = sorted.iter().map(side).collect();
        sides.windows(2).filter(|w| w[0] != w[1]).count()
    }
}

/// The mean lengths of the patch along its two directions, by its net.
fn sides(s: &BsplineSurface) -> DVec2 {
    let [nu, nv] = s.count();
    let (mut u, mut v) = (0.0, 0.0);
    for i in 0..nu {
        for j in 0..nv {
            if i > 0 {
                u += s.point(i, j).distance(s.point(i - 1, j));
            }
            if j > 0 {
                v += s.point(i, j).distance(s.point(i, j - 1));
            }
        }
    }
    DVec2::new(u / nv as f64, v / nu as f64)
}

/// The patch near `points`, which look along `map.normal` and begin with the
/// parameters of `map`.
pub fn fit_scattered(
    points: &[DVec3],
    map: &FlatMap,
    options: &ScatterOptions,
) -> Result<Scattered, ScatterError> {
    let space = |spans| KnotSpace::uniform(options.degree, 0.0, 1.0, spans, false);
    let [su, sv] = options.spans;
    let mut spaces = [
        space(su).map_err(ScatterError::Solve)?,
        space(sv).map_err(ScatterError::Solve)?,
    ];
    let mut work = Work {
        points,
        params: map.params.clone(),
        distances: vec![0.0; points.len()],
        sides: map.sides,
        options,
    };
    let (mut surface, mut rms) = work.settle(&spaces)?;
    let mut open = 0;
    for turn in 0..=FINER {
        let (middles, few) = work.finer(&surface, &spaces);
        open = few;
        if middles.iter().all(Vec::is_empty) {
            break;
        }
        let mut next = spaces.clone();
        for (space, middles) in next.iter_mut().zip(&middles) {
            for t in middles {
                *space = space.with_break(*t, 1);
            }
        }
        let count = next[0].count() * next[1].count();
        let is_full = EACH * count > points.len() || count > MOST;
        if !options.refine || is_full || turn == FINER {
            open += middles.iter().map(Vec::len).sum::<usize>();
            break;
        }
        // Points that slipped over the border come back with the better patch.
        for t in &mut work.params {
            *t = t.clamp(DVec2::splat(1e-6), DVec2::splat(1.0 - 1e-6));
        }
        (surface, rms) = work.settle(&next)?;
        spaces = next;
    }
    let folds = |(k, t): (usize, &DVec2)| {
        let [_, su, sv] = surface.ders(*t);
        !work.is_beside(k) && su.cross(sv).dot(map.normal) <= 0.0
    };
    if work.params.iter().enumerate().any(folds) {
        return Err(ScatterError::Folded);
    }
    let inner = (0..points.len()).filter(|k| !work.is_beside(*k));
    let largest = inner.map(|k| work.distances[k]).fold(0.0, f64::max);
    Ok(Scattered {
        surface,
        params: work.params,
        distances: work.distances,
        rms,
        largest,
        open,
    })
}
