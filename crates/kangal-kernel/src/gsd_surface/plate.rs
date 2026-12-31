// SPDX-License-Identifier: AGPL-3.0-or-later
//! A height over a square of a plane that bends as little as it can and still
//! has the places, slopes and bends asked for (docs/design/match-and-fill.md):
//! one B-spline sheet, whatever the number of wishes and wherever they are.

use super::SurfError;
use crate::bspline::{basis_at, BsplineSurface};
use glam::{DVec2, DVec3};

/// What the least of is taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Least {
    /// The bend: `z_xx^2 + 2 z_xy^2 + z_yy^2`.
    Bend,
    /// How the bend changes: the same with third derivatives.
    Rate,
}

/// A linear wish at the place `at`: the derivative of order `across` along the
/// unit direction `way` shall be `value`.
#[derive(Clone, Copy, Debug)]
pub struct Wish {
    pub at: DVec2,
    pub way: DVec2,
    pub across: usize,
    pub value: f64,
    /// What it counts for where not all can be had.
    pub weight: f64,
}

/// The square `centre +- half` with `spans` spans each way.
#[derive(Clone, Copy, Debug)]
pub struct Square {
    pub centre: DVec2,
    pub half: f64,
    pub spans: usize,
}

/// The height, as values at control points.
pub struct Plate {
    square: Square,
    degree: usize,
    knots: Vec<f64>,
    count: usize,
    points: Vec<f64>,
}

/// Outside the outline the bend counts this much: enough to have one answer.
const OUTSIDE: f64 = 1e-7;

/// Points of the Gauss rule with six points on -1..1, and their weights.
const GAUSS: [[f64; 2]; 6] = [
    [-0.932_469_514_203_152, 0.171_324_492_379_170],
    [-0.661_209_386_466_265, 0.360_761_573_048_139],
    [-0.238_619_186_083_197, 0.467_913_934_572_691],
    [0.238_619_186_083_197, 0.467_913_934_572_691],
    [0.661_209_386_466_265, 0.360_761_573_048_139],
    [0.932_469_514_203_152, 0.171_324_492_379_170],
];

/// A symmetric matrix of which the lower triangle within `band` is kept.
struct Band {
    n: usize,
    band: usize,
    /// Row by row, the diagonal last.
    m: Vec<f64>,
}

impl Band {
    fn new(n: usize, band: usize) -> Band {
        Band {
            n,
            band,
            m: vec![0.0; n * (band + 1)],
        }
    }

    fn slot(&self, i: usize, j: usize) -> usize {
        i * (self.band + 1) + self.band + j - i
    }

    fn add(&mut self, i: usize, j: usize, x: f64) {
        if j <= i {
            let k = self.slot(i, j);
            self.m[k] += x;
        }
    }

    fn trace(&self) -> f64 {
        (0..self.n).map(|i| self.m[self.slot(i, i)]).sum()
    }

    /// `L` with `L L^T` this matrix.
    fn factored(mut self) -> Option<Band> {
        for i in 0..self.n {
            let first = i.saturating_sub(self.band);
            for j in first..=i {
                let from = first.max(j.saturating_sub(self.band));
                let (a, b) = (self.slot(i, from), self.slot(j, from));
                let dot: f64 = (0..j - from).map(|k| self.m[a + k] * self.m[b + k]).sum();
                let at = self.slot(i, j);
                let left = self.m[at] - dot;
                self.m[at] = if i == j {
                    if !(left > 0.0) || !left.is_finite() {
                        return None;
                    }
                    left.sqrt()
                } else {
                    left / self.m[self.slot(j, j)]
                };
            }
        }
        Some(self)
    }

    fn solve(&self, mut b: Vec<f64>) -> Vec<f64> {
        for i in 0..self.n {
            let first = i.saturating_sub(self.band);
            let dot: f64 = (first..i).map(|k| self.m[self.slot(i, k)] * b[k]).sum();
            b[i] = (b[i] - dot) / self.m[self.slot(i, i)];
        }
        for i in (0..self.n).rev() {
            b[i] /= self.m[self.slot(i, i)];
            for k in i.saturating_sub(self.band)..i {
                b[k] -= self.m[self.slot(i, k)] * b[i];
            }
        }
        b
    }
}

impl Plate {
    /// The height of least `least` over the part of `square` that `inside`
    /// holds, with the `wishes`. Those that cannot be had together are met as
    /// nearly as their weights say.
    pub fn new(
        square: Square,
        least: Least,
        inside: &dyn Fn(DVec2) -> bool,
        wishes: &[Wish],
    ) -> Result<Plate, SurfError> {
        let degree = match least {
            Least::Bend => 4,
            Least::Rate => 5,
        };
        let n = square.spans;
        // All over -1..1: the derivatives of any size of part count alike.
        let mut knots = vec![-1.0; degree];
        knots.extend((0..=n).map(|k| 2.0 * k as f64 / n as f64 - 1.0));
        knots.extend(vec![1.0; degree]);
        let count = n + degree;
        let mut plate = Plate {
            square,
            degree,
            knots,
            count,
            points: vec![0.0; count * count],
        };
        let mut m = Band::new(count * count, degree * count + degree);
        plate.energy(least, inside, &mut m);
        let trace = m.trace();
        let rows: Vec<(Vec<(usize, f64)>, f64)> = wishes.iter().map(|w| plate.row(w)).collect();
        let met: f64 = rows.iter().flat_map(|r| &r.0).map(|x| x.1 * x.1).sum();
        if !(met > 0.0 && trace > 0.0) {
            return Err(SurfError::Degenerate);
        }
        let s = 1e6 * trace / met;
        for (row, _) in &rows {
            for &(a, x) in row {
                for &(b, y) in row {
                    m.add(a, b, s * x * y);
                }
            }
        }
        for i in 0..count * count {
            m.add(i, i, 1e-13 * trace);
        }
        let l = m.factored().ok_or(SurfError::Degenerate)?;
        // A wish that stays unmet pulls harder in the next pass.
        let mut pull = vec![0.0; rows.len()];
        for _ in 0..8 {
            let mut right = vec![0.0; count * count];
            for ((row, want), p) in rows.iter().zip(&pull) {
                for &(a, x) in row {
                    right[a] += s * x * (want + p);
                }
            }
            plate.points = l.solve(right);
            for ((row, want), p) in rows.iter().zip(&mut pull) {
                let got: f64 = row.iter().map(|&(a, x)| plate.points[a] * x).sum();
                *p += want - got;
            }
        }
        if plate.points.iter().any(|z| !z.is_finite()) {
            return Err(SurfError::Degenerate);
        }
        Ok(plate)
    }

    fn energy(&self, least: Least, inside: &dyn Fn(DVec2) -> bool, m: &mut Band) {
        let (p, n) = (self.degree, self.square.spans);
        let terms: &[(usize, usize, f64)] = match least {
            Least::Bend => &[(2, 0, 1.0), (1, 1, 2.0), (0, 2, 1.0)],
            Least::Rate => &[(3, 0, 1.0), (2, 1, 3.0), (1, 2, 3.0), (0, 3, 1.0)],
        };
        let h = 1.0 / n as f64;
        // The basis at the points of every span.
        let spans: Vec<Vec<(usize, Vec<Vec<f64>>)>> = (0..n)
            .map(|k| {
                let mid = (2.0 * k as f64 + 1.0) * h - 1.0;
                let at = |g: &[f64; 2]| basis_at(&self.knots, p, mid + h * g[0], 3);
                GAUSS.iter().map(at).collect()
            })
            .collect();
        for (i, su) in spans.iter().enumerate() {
            for (j, sv) in spans.iter().enumerate() {
                let mut local = vec![0.0; (p + 1).pow(4)];
                for (a, (_, bu)) in su.iter().enumerate() {
                    for (b, (_, bv)) in sv.iter().enumerate() {
                        let x = (2.0 * i as f64 + 1.0 + GAUSS[a][0]) * h - 1.0;
                        let y = (2.0 * j as f64 + 1.0 + GAUSS[b][0]) * h - 1.0;
                        let at = self.square.centre + DVec2::new(x, y) * self.square.half;
                        let here = if inside(at) { 1.0 } else { OUTSIDE };
                        let w = here * GAUSS[a][1] * GAUSS[b][1] * h * h;
                        for &(dx, dy, f) in terms {
                            let own: Vec<f64> = (0..(p + 1).pow(2))
                                .map(|k| bu[dx][k / (p + 1)] * bv[dy][k % (p + 1)])
                                .collect();
                            for (r, x) in own.iter().enumerate() {
                                for (q, y) in own.iter().enumerate().take(r + 1) {
                                    local[r * own.len() + q] += w * f * x * y;
                                }
                            }
                        }
                    }
                }
                let size = (p + 1).pow(2);
                let global = |k: usize| (i + k / (p + 1)) * self.count + j + k % (p + 1);
                for r in 0..size {
                    for q in 0..=r {
                        m.add(global(r), global(q), local[r * size + q]);
                    }
                }
            }
        }
    }

    /// The factors of the control points in a wish and what they are to give,
    /// both scaled to the weight of the wish.
    fn row(&self, w: &Wish) -> (Vec<(usize, f64)>, f64) {
        let t = (w.at - self.square.centre) / self.square.half;
        let t = t.clamp(DVec2::splat(-1.0), DVec2::ONE);
        let (iu, bu) = basis_at(&self.knots, self.degree, t.x, 2);
        let (iv, bv) = basis_at(&self.knots, self.degree, t.y, 2);
        let mut out = Vec::with_capacity((self.degree + 1).pow(2));
        for r in 0..=self.degree {
            for q in 0..=self.degree {
                let d = |a: usize, b: usize| bu[a][r] * bv[b][q];
                let x = match w.across {
                    0 => d(0, 0),
                    1 => w.way.x * d(1, 0) + w.way.y * d(0, 1),
                    _ => {
                        w.way.x * w.way.x * d(2, 0)
                            + 2.0 * w.way.x * w.way.y * d(1, 1)
                            + w.way.y * w.way.y * d(0, 2)
                    }
                };
                out.push(((iu + r) * self.count + iv + q, x));
            }
        }
        let size = out.iter().map(|x| x.1 * x.1).sum::<f64>().sqrt();
        let f = w.weight / size.max(1e-300);
        for x in &mut out {
            x.1 *= f;
        }
        (out, w.value * self.square.half.powi(w.across as i32) * f)
    }

    /// The height at a place of the plane.
    pub fn height(&self, at: DVec2) -> f64 {
        let t = (at - self.square.centre) / self.square.half;
        let t = t.clamp(DVec2::splat(-1.0), DVec2::ONE);
        let (iu, bu) = basis_at(&self.knots, self.degree, t.x, 0);
        let (iv, bv) = basis_at(&self.knots, self.degree, t.y, 0);
        let mut z = 0.0;
        for (r, x) in bu[0].iter().enumerate() {
            for (q, y) in bv[0].iter().enumerate() {
                z += x * y * self.points[(iu + r) * self.count + iv + q];
            }
        }
        z
    }

    /// The sheet over the plane `o + x X + y Y` with heights along `up`; its
    /// parameters are the lengths `x` and `y`.
    pub fn sheet(
        &self,
        o: DVec3,
        x: DVec3,
        y: DVec3,
        up: DVec3,
    ) -> Result<BsplineSurface, SurfError> {
        let (p, half) = (self.degree, self.square.half);
        let place = |i: usize| self.knots[i + 1..=i + p].iter().sum::<f64>() / p as f64 * half;
        let c = self.square.centre;
        let points = (0..self.count * self.count)
            .map(|k| {
                let (i, j) = (k / self.count, k % self.count);
                o + x * (c.x + place(i)) + y * (c.y + place(j)) + up * self.points[k]
            })
            .collect();
        let knots = |c: f64| self.knots.iter().map(|k| c + half * k).collect::<Vec<_>>();
        BsplineSurface::new(
            [p, p],
            [knots(c.x), knots(c.y)],
            [self.count; 2],
            points,
            None,
        )
        .map_err(|_| SurfError::Degenerate)
    }
}

#[cfg(test)]
#[path = "plate_tests.rs"]
mod tests;
