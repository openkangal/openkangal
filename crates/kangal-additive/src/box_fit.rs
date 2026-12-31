// SPDX-License-Identifier: AGPL-3.0-or-later
//! Ways of many points as moved points of a box round them
//! (docs/design/additive.md, "As true faces"): the box is a Bezier volume (the
//! free-form deformation of Sederberg and Parry), so a body bent with it keeps
//! its faces. The moves are those of the least squares.

use glam::DVec3;

/// The degrees along a side that are tried, and how many points of the box
/// there may be.
const DEGREES: [usize; 4] = [2, 3, 5, 8];
const MOST_POINTS: usize = 300;
/// Of more places than this only some are looked at for the fit; the rest is measured at
/// all.
const MOST_PLACES: usize = 6000;
/// Then the box is cut into so many cells along each side, and each gives one place.
const CELLS: usize = 18;
/// Moves that nothing asks for stay small. Of a box with many points some hardly move the
/// skin: with 1e-12 one of them went 6 mm for a warping of 0.2, with this 0.5, and the
/// skin is met as well.
const CALM: f64 = 2e-8;

/// A box whose moved points say where all goes.
#[derive(Clone, Debug, PartialEq)]
pub struct BoxFit {
    /// Points along x, y and z.
    pub sides: [usize; 3],
    /// How far each is moved, x fastest, then y, mm.
    pub by: Vec<DVec3>,
    /// The farthest any place is from where it should go, mm.
    pub rest: f64,
}

/// The Bernstein polynomials of degree `d` at `t`.
fn bernstein(d: usize, t: f64) -> Vec<f64> {
    let mut out = vec![1.0];
    for n in 1..=d {
        let mut next = vec![0.0; n + 1];
        for (i, b) in out.iter().enumerate() {
            next[i] += (1.0 - t) * b;
            next[i + 1] += t * b;
        }
        out = next;
    }
    out
}

/// The share of every point of the box at `p`, 0 to 1 each way.
fn shares(sides: [usize; 3], p: DVec3) -> Vec<f64> {
    let [a, b, c] = [0, 1, 2].map(|k| bernstein(sides[k] - 1, p[k]));
    let mut out = Vec::with_capacity(a.len() * b.len() * c.len());
    for z in &c {
        for y in &b {
            out.extend(a.iter().map(|x| x * y * z));
        }
    }
    out
}

/// Solves `matrix x = right` in place (Cholesky); false when it cannot.
fn solve(matrix: &mut [Vec<f64>], right: &mut [DVec3]) -> bool {
    let n = right.len();
    for i in 0..n {
        for j in 0..=i {
            let dot: f64 = (0..j).map(|k| matrix[i][k] * matrix[j][k]).sum();
            let own = matrix[i][j] - dot;
            if i == j {
                if own.is_nan() || own <= 0.0 {
                    return false;
                }
                matrix[i][i] = own.sqrt();
            } else {
                matrix[i][j] = own / matrix[j][j];
            }
        }
    }
    for (i, row) in matrix.iter().enumerate() {
        let known: DVec3 = right.iter().zip(&row[..i]).map(|(r, m)| *r * *m).sum();
        right[i] = (right[i] - known) / row[i];
    }
    for i in (0..n).rev() {
        let known: DVec3 = (i + 1..n).map(|k| right[k] * matrix[k][i]).sum();
        right[i] = (right[i] - known) / matrix[i][i];
    }
    true
}

/// Where a point is (0 to 1 each way), how much it counts and its way.
type Point = (DVec3, f64, DVec3);

/// The points the fit looks at: of many the heaviest of each cell, with the weight of
/// all in it. Every n-th would not do: the nodes of a mesh are numbered row by row, so
/// whole edges can be passed over, and there nothing holds the box.
fn looked_at(all: &[Point]) -> Vec<Point> {
    if all.len() <= MOST_PLACES {
        return all.to_vec();
    }
    let mut cells: Vec<Option<(usize, f64)>> = vec![None; CELLS.pow(3)];
    for (n, (p, weight, _)) in all.iter().enumerate() {
        let [x, y, z] = [0, 1, 2].map(|k| ((p[k] * CELLS as f64) as usize).min(CELLS - 1));
        let (heaviest, whole) = cells[x + CELLS * (y + CELLS * z)].get_or_insert((n, 0.0));
        *whole += weight;
        if *weight > all[*heaviest].1 {
            *heaviest = n;
        }
    }
    let used = cells.into_iter().flatten();
    used.map(|(n, whole)| (all[n].0, whole, all[n].2)).collect()
}

/// The moves of a box with `sides` points, fitted to `some` of `all` and measured at all.
fn fitted(sides: [usize; 3], some: &[Point], all: &[Point]) -> Option<BoxFit> {
    let n = sides.iter().product();
    let mut matrix = vec![vec![0.0; n]; n];
    let mut right = vec![DVec3::ZERO; n];
    let mut whole = 0.0;
    for (p, weight, way) in some {
        let own = shares(sides, *p);
        whole += weight;
        let rows = matrix.iter_mut().zip(&mut right).zip(&own);
        for (i, ((row, right), share)) in rows.enumerate() {
            let v = weight * share;
            *right += *way * v;
            for (m, s) in row[..=i].iter_mut().zip(&own) {
                *m += v * s;
            }
        }
    }
    for (i, row) in matrix.iter_mut().enumerate() {
        row[i] += CALM * whole;
    }
    if !solve(&mut matrix, &mut right) {
        return None;
    }
    let off = |(p, _, way): &Point| {
        let own = shares(sides, *p);
        let got: DVec3 = own.iter().zip(&right).map(|(s, by)| *by * *s).sum();
        (got - *way).length()
    };
    let rest = all.iter().map(off).fold(0.0, kangal_field::larger);
    Some(BoxFit {
        sides,
        by: right,
        rest,
    })
}

/// The box from `lo` to `hi` that moves the `points` by their `ways`, with as
/// few points of its own as keep every one within `limit`; else the nearest
/// there is. `weights`: how much each point counts. `None`: there is nothing
/// to fit.
pub fn fit_box(
    [lo, hi]: [DVec3; 2],
    points: &[DVec3],
    weights: &[f64],
    ways: &[DVec3],
    limit: f64,
) -> Option<BoxFit> {
    let size = hi - lo;
    let place = |p: DVec3| {
        let one = |k: usize| match size[k] > 1e-9 {
            true => ((p[k] - lo[k]) / size[k]).clamp(0.0, 1.0),
            false => 0.5,
        };
        DVec3::new(one(0), one(1), one(2))
    };
    let all = points.iter().zip(weights).zip(ways);
    let all: Vec<Point> = all
        .filter(|((_, w), _)| **w > 0.0)
        .map(|((p, w), way)| (place(*p), *w, *way))
        .collect();
    if all.is_empty() || !all.iter().all(|a| a.0.is_finite() && a.2.is_finite()) {
        return None;
    }
    let some = looked_at(&all);
    let mut steps = [0usize; 3];
    let sides = |steps: [usize; 3]| steps.map(|s| DEGREES[s] + 1);
    let mut best = fitted(sides(steps), &some, &all)?;
    while best.rest > limit {
        // The direction that helps most.
        let finer = (0..3).filter_map(|k| {
            let mut next = steps;
            next[k] += 1;
            if next[k] >= DEGREES.len() || sides(next).iter().product::<usize>() > MOST_POINTS {
                return None;
            }
            Some((next, fitted(sides(next), &some, &all)?))
        });
        let Some((next, fit)) = finer.min_by(|a, b| a.1.rest.total_cmp(&b.1.rest)) else {
            break;
        };
        // One degree more may bring nothing where two would.
        steps = next;
        if fit.rest < best.rest {
            best = fit;
        }
    }
    Some(best)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: DVec3 = DVec3::new(100.0, 40.0, 20.0);

    /// Places all over a box of 100 by 40 by 20, bent by `way`.
    fn fit(limit: f64, way: impl Fn(DVec3) -> DVec3) -> BoxFit {
        let mut points = Vec::new();
        for i in 0..=24 {
            for j in 0..=6 {
                for k in 0..=4 {
                    let at =
                        DVec3::new(f64::from(i) / 24.0, f64::from(j) / 6.0, f64::from(k) / 4.0);
                    points.push(at * SIZE);
                }
            }
        }
        let ways: Vec<DVec3> = points.iter().map(|p| way(*p)).collect();
        let weights = vec![1.0; points.len()];
        fit_box([DVec3::ZERO, SIZE], &points, &weights, &ways, limit).unwrap()
    }

    #[test]
    fn a_bend_comes_back_as_it_was() {
        let bend = fit(1e-4, |p| DVec3::Z * 2e-4 * p.x * p.x);
        assert_eq!(bend.sides, [3; 3]);
        assert!(bend.rest < 1e-5, "{}", bend.rest);
        // A parabola of 2 mm: the last point has all of it, the middle none.
        assert!((bend.by[2].z - 2.0).abs() < 1e-4 && bend.by[1].z.abs() < 1e-4);
        assert!(fit(1e-6, |_| DVec3::ZERO).rest < 1e-12);
    }

    #[test]
    fn a_wave_asks_for_more_points_along_it() {
        let wave = |p: DVec3| DVec3::Z * 0.5 * (p.x / 100.0 * std::f64::consts::TAU).sin();
        let own = fit(0.02, wave);
        assert_eq!(own.sides, [6, 3, 3]);
        assert!(own.rest < 0.02, "{}", own.rest);
        assert!(fit(0.001, wave).rest < 0.001);
    }

    /// The skin of a fine mesh of 20 nodes in a row: every fourth would leave whole edges
    /// out.
    #[test]
    fn many_nodes_in_rows_are_looked_at_everywhere() {
        let [nx, ny, nz] = [160, 40, 19];
        let mut points = Vec::new();
        for i in 0..=nx {
            for j in 0..=ny {
                for k in 0..=nz {
                    if [i, j, k].contains(&0) || i == nx || j == ny || k == nz {
                        let of = |n: i32, all: i32| f64::from(n) / f64::from(all);
                        points.push(DVec3::new(of(i, nx), of(j, ny), of(k, nz)) * SIZE);
                    }
                }
            }
        }
        assert!(points.len() > 2 * MOST_PLACES);
        let bend = |p: &DVec3| DVec3::new(-1e-3 * p.x, 1e-3 * p.z, 2e-5 * p.x * p.x);
        let ways: Vec<DVec3> = points.iter().map(bend).collect();
        let weights = vec![1.0; points.len()];
        let own = fit_box([DVec3::ZERO, SIZE], &points, &weights, &ways, 1e-4).unwrap();
        assert_eq!(own.sides, [3; 3]);
        assert!(own.rest < 1e-5, "{}", own.rest);
    }
}
