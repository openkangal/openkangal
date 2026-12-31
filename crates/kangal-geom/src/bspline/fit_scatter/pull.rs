// SPDX-License-Identifier: AGPL-3.0-or-later
//! A surface pulled to scattered points (docs/design/surface-fitting.md §9). What
//! is kept small beside the distances is the bending of the *change*, so the
//! surface keeps its own shape where nothing pulls.

use super::super::space::{basis_at, Cholesky};
use super::super::{BsplineCurve, BsplineError, BsplineSurface, SurfaceError};
use super::{foot, ScatterError, EACH, MOST};
use crate::parallel;
use glam::{DVec2, DVec3};

/// How a surface is pulled.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PullOptions {
    /// Spans along each direction, at least.
    pub spans: usize,
    /// Rows of control points that stay along each border `u = 0`, `u = 1`,
    /// `v = 0`, `v = 1`: 1 keeps the place, 2 the tangent plane too, 3 the
    /// curvature.
    pub held: [usize; 4],
    /// Points farther than this pull no more, mm; 0: all do.
    pub most: f64,
    /// The weight of the bending of the change.
    pub smooth: f64,
}

#[derive(Clone, Debug)]
pub struct Pulled {
    pub surface: BsplineSurface,
    /// Which points pulled.
    pub used: Vec<usize>,
    /// Their distances from the surface before and after: root mean square, and
    /// the largest.
    pub before: [f64; 2],
    pub after: [f64; 2],
    /// The farthest a control point moved.
    pub moved: f64,
}

const ROUNDS: usize = 5;
/// The weight of the way along the surface beside that across it.
const ALONG: f64 = 0.01;

/// `s` with at least degree 3 along `v` and no span longer than a `spans`-th.
fn finer_v(s: &BsplineSurface, spans: usize) -> Result<BsplineSurface, SurfaceError> {
    let knots = |error| SurfaceError::Knots { dir: 1, error };
    let [p, q] = s.degree();
    let [nu, nv] = s.count();
    let mut out = s.clone();
    if q < 3 {
        let row = |i: usize| {
            let own = s.points()[i * nv..(i + 1) * nv].to_vec();
            BsplineCurve::new(q, s.knots(1).to_vec(), own, None)?.elevate(3 - q)
        };
        let rows: Vec<BsplineCurve> = (0..nu).map(row).collect::<Result<_, _>>().map_err(knots)?;
        let along = [s.knots(0).to_vec(), rows[0].knots().to_vec()];
        let count = [nu, rows[0].points().len()];
        let net = rows.iter().flat_map(|r| r.points().to_vec()).collect();
        out = BsplineSurface::new([p, 3], along, count, net, None)?;
    }
    let breaks = out.breaks(1);
    let whole = breaks[breaks.len() - 1] - breaks[0];
    for w in breaks.windows(2) {
        let parts = ((w[1] - w[0]) / whole * spans as f64 - 1e-9)
            .ceil()
            .max(1.0) as usize;
        for k in 1..parts {
            let t = w[0] + (w[1] - w[0]) * k as f64 / parts as f64;
            out = out.insert_knot(1, t, 1)?;
        }
    }
    Ok(out)
}

/// The free control points: `iu..iu + nu` by `iv..iv + nv`.
struct Free {
    from: [usize; 2],
    count: [usize; 2],
    /// Of the whole net.
    all: [usize; 2],
}

impl Free {
    fn new(all: [usize; 2], held: [usize; 4]) -> Option<Free> {
        let count = |d: usize| all[d].checked_sub(held[2 * d] + held[2 * d + 1]);
        let count = [count(0)?, count(1)?];
        (count[0] > 0 && count[1] > 0).then_some(Free {
            from: [held[0], held[2]],
            count,
            all,
        })
    }

    /// The number of the unknown point `(i, j)` of the net.
    fn number(&self, i: usize, j: usize) -> Option<usize> {
        let (a, b) = (i.checked_sub(self.from[0])?, j.checked_sub(self.from[1])?);
        (a < self.count[0] && b < self.count[1]).then_some(a * self.count[1] + b)
    }

    /// Triples of the net in a row, as their numbers.
    fn threes(&self) -> Vec<[Option<usize>; 3]> {
        let [nu, nv] = self.all;
        let mut out = Vec::new();
        for i in 0..nu {
            for j in 0..nv {
                if i + 2 < nu {
                    out.push([0, 1, 2].map(|k| self.number(i + k, j)));
                }
                if j + 2 < nv {
                    out.push([0, 1, 2].map(|k| self.number(i, j + k)));
                }
            }
        }
        out.retain(|t| t.iter().any(Option::is_some));
        out
    }
}

/// The basis at a foot over the free points, with their sum.
fn basis(s: &BsplineSurface, free: &Free, t: DVec2) -> (Vec<(usize, f64)>, f64) {
    let ([p, q], [nu, nv]) = (s.degree(), s.count());
    let (iu, bu) = basis_at(s.knots(0), p, nu, t.x, 0);
    let (iv, bv) = basis_at(s.knots(1), q, nv, t.y, 0);
    let mut out = Vec::with_capacity(bu.len() * bv.len());
    for (r, x) in bu.iter().enumerate() {
        for (c, y) in bv.iter().enumerate() {
            if let Some(k) = free.number(iu + r, iv + c) {
                out.push((k, x * y));
            }
        }
    }
    let sum = out.iter().map(|b| b.1).sum();
    (out, sum)
}

/// The changes of the free points that bring the feet `at` nearest to their
/// points; `last` are those of the round before.
fn change(
    first: &BsplineSurface,
    free: &Free,
    at: &[(DVec3, DVec2, DVec3)],
    last: &[DVec3],
    smooth: f64,
) -> Result<Vec<DVec3>, BsplineError> {
    let [p, q] = first.degree().map(|d| d.max(2));
    let nv = free.count[1];
    let count = 3 * free.count[0] * nv;
    let start = |k: usize| {
        let k = k / 3;
        3 * ((k / nv).saturating_sub(p) * nv + (k % nv).saturating_sub(q))
    };
    let starts: Vec<usize> = (0..count).map(start).collect();
    let mut a: Vec<Vec<f64>> = (0..count).map(|k| vec![0.0; k + 1 - starts[k]]).collect();
    let mut b = vec![[0.0; 4]; count];
    let each = 1.0 / at.len().max(1) as f64;
    for (y, t, normal) in at {
        let (own, sum) = basis(first, free, *t);
        // Beside a held border a point cannot be met and must not pull.
        let weight = each * sum.powi(4);
        let away = normal.dot(*y - first.eval(*t));
        let before: DVec3 = own.iter().map(|(k, b)| *b * last[*k]).sum();
        let n = normal.to_array();
        for (k, x) in &own {
            for c in 0..3 {
                let row = 3 * k + c;
                b[row][0] += x * (weight * n[c] * away + each * ALONG * before[c]);
                for (l, z) in &own {
                    for d in 0..3 {
                        let column = 3 * l + d;
                        if column > row {
                            continue;
                        }
                        let same = if c == d { each * ALONG } else { 0.0 };
                        a[row][column - starts[row]] += x * z * (weight * n[c] * n[d] + same);
                    }
                }
            }
        }
    }
    let trace: f64 = a.iter().filter_map(|r| r.last()).sum();
    // The squares of a second difference sum to 6.
    let threes = free.threes();
    let share = smooth * trace / (18.0 * threes.len().max(1) as f64);
    for three in threes {
        for (k, x) in three.iter().zip([1.0, -2.0, 1.0]) {
            for (l, y) in three.iter().zip([1.0, -2.0, 1.0]) {
                let (Some(k), Some(l)) = (k, l) else { continue };
                if l > k {
                    continue;
                }
                for c in 0..3 {
                    let row = 3 * k + c;
                    a[row][3 * l + c - starts[row]] += share * x * y;
                }
            }
        }
    }
    Cholesky::new(starts, a)?.solve(&mut b);
    let point = |k: usize| DVec3::new(b[3 * k][0], b[3 * k + 1][0], b[3 * k + 2][0]);
    Ok((0..count / 3).map(point).collect())
}

/// The feet of `points` on `s`, beginning at the nearest of a grid of places.
fn first_feet(s: &BsplineSurface, points: &[DVec3]) -> Vec<DVec2> {
    const SIDE: usize = 24;
    let [u, v] = s.domain();
    let place = |k: usize| {
        let part = DVec2::new((k / SIDE) as f64, (k % SIDE) as f64) / (SIDE - 1) as f64;
        DVec2::new(u[0] + (u[1] - u[0]) * part.x, v[0] + (v[1] - v[0]) * part.y)
    };
    let grid: Vec<(DVec2, DVec3)> = (0..SIDE * SIDE)
        .map(|k| (place(k), s.eval(place(k))))
        .collect();
    let near = |k: usize| {
        let away = |g: &(DVec2, DVec3)| g.1.distance_squared(points[k]);
        let best = grid.iter().min_by(|a, b| away(a).total_cmp(&away(b)));
        foot(s, points[k], best.map_or(place(0), |g| g.0))
    };
    parallel::map_if(points.len() > 500, points.len(), near)
}

fn spread(distances: impl Iterator<Item = f64>) -> [f64; 2] {
    let (mut sum, mut most, mut count) = (0.0, 0.0_f64, 0.0_f64);
    for d in distances {
        sum += d * d;
        most = most.max(d);
        count += 1.0;
    }
    [(sum / count.max(1.0)).sqrt(), most]
}

/// `s` (no weights, not closed) pulled to `points`.
pub fn pull_to_points(
    s: &BsplineSurface,
    points: &[DVec3],
    options: &PullOptions,
) -> Result<Pulled, ScatterError> {
    if s.is_rational() || s.periodic() != [false; 2] {
        return Err(ScatterError::Surface(SurfaceError::BadDomain));
    }
    let made = finer_v(s, options.spans).and_then(|s| finer_v(&s.transposed(), options.spans));
    let first = made.map_err(ScatterError::Surface)?.transposed();
    let few = |points: usize| ScatterError::TooFew {
        points,
        coefficients: first.count()[0] * first.count()[1],
    };
    let free = Free::new(first.count(), options.held).ok_or_else(|| few(points.len()))?;
    let [u, v] = first.domain();
    let is_inner = |t: DVec2| t.x > u[0] && t.x < u[1] && t.y > v[0] && t.y < v[1];
    let feet = first_feet(&first, points);
    let away = |k: usize| first.eval(feet[k]).distance(points[k]);
    let used: Vec<usize> = (0..points.len())
        .filter(|k| is_inner(feet[*k]) && (options.most <= 0.0 || away(*k) <= options.most))
        .collect();
    let unknown = free.count[0] * free.count[1];
    if unknown > MOST / 2 || used.len() < EACH * unknown {
        return Err(few(used.len()));
    }
    let before = spread(used.iter().map(|k| away(*k)));
    let mut params: Vec<DVec2> = used.iter().map(|k| feet[*k]).collect();
    let mut changes = vec![DVec3::ZERO; unknown];
    let mut surface = first.clone();
    for _ in 0..ROUNDS {
        if crate::interrupt::stopped() {
            return Err(ScatterError::Stopped);
        }
        let at: Vec<(DVec3, DVec2, DVec3)> = used
            .iter()
            .zip(&params)
            .filter(|(_, t)| is_inner(**t))
            .map(|(k, t)| (points[*k], *t, surface.normal(*t)))
            .collect();
        changes =
            change(&first, &free, &at, &changes, options.smooth).map_err(ScatterError::Solve)?;
        let mut net = first.points().to_vec();
        for i in 0..free.all[0] {
            for j in 0..free.all[1] {
                if let Some(k) = free.number(i, j) {
                    net[i * free.all[1] + j] += changes[k];
                }
            }
        }
        let knots = [first.knots(0).to_vec(), first.knots(1).to_vec()];
        surface = BsplineSurface::new(first.degree(), knots, first.count(), net, None)
            .map_err(ScatterError::Surface)?;
        let next = |k: usize| foot(&surface, points[used[k]], params[k]);
        params = parallel::map_if(used.len() > 1000, used.len(), next);
    }
    let off = |(k, t): (&usize, &DVec2)| surface.eval(*t).distance(points[*k]);
    let after = spread(used.iter().zip(&params).map(off));
    Ok(Pulled {
        surface,
        used,
        before,
        after,
        moved: changes.iter().map(|c| c.length()).fold(0.0, f64::max),
    })
}
