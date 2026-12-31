// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tight bends of a B-spline surface in the search for its closest point
//! (docs/design/surface-fitting.md §5, "Points beside a sharp edge").
//!
//! The leading edge of a blade turns by half a turn between two seeds of the
//! closest-point search. The seeds nearest to a point beside it then lead to
//! one side of the edge, and the foot on the other side, or on the nose
//! itself, is never looked for. Where the rows of seeds turn that fast is
//! noted once, and a point near such a bend looks along it more finely.

use super::*;
use crate::bspline::MAXP1;

/// The chords from seed to seed turn by more than this (radians) at a bend.
const TURN: f64 = 0.5;
/// Places looked at along a bend, for each length between seeds.
const FINE: usize = 16;

/// A bend across direction `dir`, over the parameters `range`.
#[derive(Clone, Debug)]
pub(super) struct Bend {
    dir: usize,
    range: [f64; 2],
    /// Lengths between seeds it reaches over.
    cells: usize,
    /// A ball round its seeds with what lies between them.
    centre: DVec3,
    radius: f64,
    /// The places looked at, once worked out ([`BsplineSurface::looks`]).
    looks: Vec<Look>,
}

/// A parameter with the basis functions there.
#[derive(Clone, Debug)]
struct Look {
    t: f64,
    span: usize,
    basis: [f64; MAXP1],
}

/// The bends of a surface from its `seeds`, a grid of `rows` by `columns`.
pub(super) fn bends(seeds: &[(DVec2, DVec3)], columns: usize) -> Vec<Bend> {
    let rows = seeds.len() / columns.max(1);
    let mut out = Vec::new();
    for dir in 0..2 {
        let (along, lines) = if dir == 0 {
            (rows, columns)
        } else {
            (columns, rows)
        };
        let at = |i: usize, line: usize| {
            let k = if dir == 0 {
                i * columns + line
            } else {
                line * columns + i
            };
            seeds[k]
        };
        let turns = |i: usize| {
            (0..lines).any(|line| {
                let [a, b, c] = [i - 1, i, i + 1].map(|k| at(k, line).1);
                let (to, on) = (b - a, c - b);
                to.length().min(on.length()) > tol::LINEAR && to.angle_between(on) > TURN
            })
        };
        let mut i = 1;
        while i + 1 < along {
            if !turns(i) {
                i += 1;
                continue;
            }
            let first = i - 1;
            while i + 1 < along && turns(i) {
                i += 1;
            }
            let points: Vec<DVec3> = (first..=i)
                .flat_map(|k| (0..lines).map(move |line| (k, line)))
                .map(|(k, line)| at(k, line).1)
                .collect();
            let centre = points.iter().sum::<DVec3>() / points.len() as f64;
            let reach = |p: &DVec3| p.distance(centre);
            let widest = (first..i)
                .flat_map(|k| (0..lines).map(move |line| (k, line)))
                .map(|(k, line)| at(k, line).1.distance(at(k + 1, line).1))
                .fold(0.0, f64::max);
            out.push(Bend {
                dir,
                range: [at(first, 0).0[dir], at(i, 0).0[dir]],
                cells: i - first,
                centre,
                radius: points.iter().map(reach).fold(0.0, f64::max) + widest,
                looks: Vec::new(),
            });
        }
    }
    out
}

impl BsplineSurface {
    /// The places looked at along `bend`, with the basis functions there: a
    /// search asks for all of them, and there are hundreds of thousands of
    /// searches when two such surfaces are intersected.
    pub(super) fn with_looks(&self, mut bend: Bend) -> Bend {
        let n = bend.cells * FINE;
        let ([a, b], dir) = (bend.range, bend.dir);
        bend.looks = (0..=n)
            .map(|k| {
                let t = a + (b - a) * k as f64 / n as f64;
                let at = self.param(dir, t);
                let span = self.span(dir, at);
                let basis = basis_values(&self.knots[dir], self.degree[dir], span, at);
                Look { t, span, basis }
            })
            .collect();
        bend
    }

    /// The points at `looks` along direction `dir`, the other parameter being
    /// `fixed`: those [`BsplineSurface::eval`] gives, to the last bit.
    fn along(&self, dir: usize, fixed: f64, looks: &[Look]) -> Vec<DVec3> {
        let fixed = self.param(1 - dir, fixed);
        let over = self.span(1 - dir, fixed);
        let basis = basis_values(&self.knots[1 - dir], self.degree[1 - dir], over, fixed);
        let [p, q] = self.degree;
        // The sum along `v` within one row of control points.
        let row = |i: usize, span: usize, basis: &[f64; MAXP1]| {
            let (points, weights) = self.row(i, span - q, q);
            let (mut sum, mut w) = (DVec3::ZERO, 0.0);
            match weights {
                Some(weights) => {
                    for ((b, &point), weight) in basis.iter().zip(points).zip(weights) {
                        sum += point * (b * weight);
                        w += b * weight;
                    }
                }
                None => {
                    for (b, &point) in basis.iter().zip(points) {
                        sum += point * *b;
                    }
                }
            }
            (sum, w)
        };
        let over_rows = |basis: &[f64; MAXP1], row: &mut dyn FnMut(usize) -> (DVec3, f64)| {
            let (mut a, mut w) = (DVec3::ZERO, 0.0);
            for (r, n) in basis.iter().enumerate().take(p + 1) {
                let (sum, weight) = row(r);
                w += weight * n;
                a += sum * *n;
            }
            match self.weights {
                Some(_) => a / w,
                None => a,
            }
        };
        if dir == 1 {
            let of =
                |look: &Look| over_rows(&basis, &mut |r| row(over - p + r, look.span, &look.basis));
            return looks.iter().map(of).collect();
        }
        // Along `u` neighbouring places share most of their rows.
        let first = looks.iter().map(|l| l.span).min().unwrap_or(p) - p;
        let last = looks.iter().map(|l| l.span).max().unwrap_or(p);
        let mut rows: Vec<Option<(DVec3, f64)>> = vec![None; last - first + 1];
        let of = |look: &Look| {
            over_rows(&look.basis, &mut |r| {
                let i = look.span - p + r;
                *rows[i - first].get_or_insert_with(|| row(i, over, &basis))
            })
        };
        looks.iter().map(of).collect()
    }

    /// Places on the bends that may be nearer to `p` than `within`, on the
    /// line through `found`, where the search ended.
    pub(super) fn on_bends(&self, p: DVec3, within: f64, found: DVec2) -> Vec<DVec2> {
        let mut out = Vec::new();
        // The balls lie beside the seeds, the places on the surface.
        let home = self.cache.home(p);
        for bend in &self.cache.near.bends {
            if home.distance(bend.centre) > bend.radius + within {
                continue;
            }
            let n = bend.looks.len() - 1;
            let points = self.along(bend.dir, found[1 - bend.dir], &bend.looks);
            let looks: Vec<(f64, DVec2)> = (bend.looks.iter().zip(points))
                .map(|(look, at)| {
                    let mut uv = found;
                    uv[bend.dir] = look.t;
                    (at.distance(p), uv)
                })
                .collect();
            let lowest = |k: usize| {
                let d = looks[k].0;
                (k == 0 || d <= looks[k - 1].0) && (k == n || d < looks[k + 1].0)
            };
            let mut low: Vec<(f64, DVec2)> =
                (0..=n).filter(|&k| lowest(k)).map(|k| looks[k]).collect();
            low.sort_by(|x, y| x.0.total_cmp(&y.0));
            out.extend(low.into_iter().take(2).map(|x| x.1));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The nose of a foil along `u` and along `v`, plain and with weights.
    #[test]
    fn places_along_a_bend_are_the_points_of_the_surface() {
        let nose = |k: usize| {
            let a = -1.4 + 0.4 * k as f64;
            DVec3::new(20.0 * (1.0 - a.cos()), 0.4 * a.sin(), 0.0)
        };
        let foil = |i: usize, j: usize| nose(i) + DVec3::new(0.3, 0.1, 30.0) * j as f64;
        let clamped = |n: usize| -> Vec<f64> {
            let last = (n - 3) as f64;
            let inner = (1..n - 3).map(|k| k as f64);
            [0.0; 4].into_iter().chain(inner).chain([last; 4]).collect()
        };
        let grid = |a: usize, b: usize| (0..a * b).map(move |k| (k / b, k % b));
        for turned in [false, true] {
            for heavy in [false, true] {
                let count = if turned { [4, 8] } else { [8, 4] };
                let points = grid(count[0], count[1])
                    .map(|(i, j)| if turned { foil(j, i) } else { foil(i, j) })
                    .collect();
                let weights: Vec<f64> = grid(count[0], count[1])
                    .map(|(i, j)| 1.0 + 0.1 * ((i + 2 * j) % 3) as f64)
                    .collect();
                let knots = count.map(clamped);
                let weights = heavy.then_some(weights);
                let s = BsplineSurface::new([3, 3], knots, count, points, weights).unwrap();
                let bends = &s.cache.near.bends;
                assert!(!bends.is_empty());
                for bend in bends {
                    assert_eq!(bend.looks.len(), bend.cells * FINE + 1);
                    for fixed in [0.0, 0.37, 1.0] {
                        let points = s.along(bend.dir, fixed, &bend.looks);
                        for (look, p) in bend.looks.iter().zip(points) {
                            let mut uv = DVec2::splat(fixed);
                            uv[bend.dir] = look.t;
                            assert_eq!(s.eval(uv), p);
                        }
                    }
                }
            }
        }
    }
}
