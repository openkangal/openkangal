// SPDX-License-Identifier: AGPL-3.0-or-later
//! A table as a sum of poles, which is a thing in time: it answers after the
//! cause, and it can be asked at every frequency whether it sends out more than
//! goes in.
//!
//! The poles come by the way of B. Gustavsen, A. Semlyen, IEEE Trans. Power
//! Deliv. 14 (1999) 1052; that a matrix has the frequencies as eigenvalues at
//! which a singular value is 1 is by S. Boyd, V. Balakrishnan, P. Kabamba, Math.
//! Control Signals Syst. 2 (1989) 207.

use super::largest_out;
use crate::vector::NOTHING;
use crate::Matrix;
use faer::{c64, Mat};
use std::f64::consts::TAU;

/// Rounds in which the poles move.
const ROUNDS: usize = 10;
/// Noise of the last digits of a file.
const SILENT: f64 = 1e-6;

/// What a table is as a sum of poles.
#[derive(Clone, Debug)]
pub struct Fit {
    /// rad/s; of a pair the one with a positive imaginary part.
    pub poles: Vec<c64>,
    /// How many there are, a pair as two.
    pub order: usize,
    /// The largest error of an entry.
    pub rest: f64,
    /// The frequency, Hz, at which it sends out the most, and how much of what
    /// goes in; `None` when it never sends out more. Without an end: beyond all
    /// frequencies.
    pub loudest: Option<(f64, f64)>,
}

/// Makes the first `count` columns an upper triangle and turns the others
/// with them (A. S. Householder's mirrors).
fn triangle(columns: &mut [Vec<f64>], count: usize) {
    let rows = columns[0].len();
    for k in 0..count.min(rows) {
        let size = columns[k][k..].iter().map(|v| v * v).sum::<f64>().sqrt();
        if size == 0.0 {
            continue;
        }
        let mut v = columns[k][k..].to_vec();
        v[0] += if v[0] < 0.0 { -size } else { size };
        let square: f64 = v.iter().map(|v| v * v).sum();
        for c in &mut columns[k..] {
            let along: f64 = c[k..].iter().zip(&v).map(|(a, b)| a * b).sum();
            let by = 2.0 * along / square;
            c[k..].iter_mut().zip(&v).for_each(|(c, v)| *c -= by * v);
        }
    }
}

/// The numbers with which all but the last of `columns` come nearest to it.
fn nearest(mut columns: Vec<Vec<f64>>) -> Vec<f64> {
    let count = columns.len() - 1;
    let sizes: Vec<f64> = columns[..count]
        .iter()
        .map(|c| c.iter().map(|v| v * v).sum::<f64>().sqrt())
        .collect();
    for (c, size) in columns.iter_mut().zip(&sizes) {
        c.iter_mut().for_each(|v| *v /= size.max(1e-300));
    }
    triangle(&mut columns, count);
    let mut out = vec![0.0; count];
    for k in (0..count).rev() {
        let own = columns[k][k];
        let known: f64 = (k + 1..count).map(|j| columns[j][k] * out[j]).sum();
        // A column that says nothing new counts nothing.
        if own.abs() > 1e-14 {
            out[k] = (columns[count][k] - known) / own;
        }
    }
    let scaled = out.iter().zip(&sizes);
    scaled.map(|(v, size)| v / size.max(1e-300)).collect()
}

/// `1/(s - p)`, or both numbers of a pair, at `s = j w`.
fn parts(poles: &[c64], w: f64) -> Vec<c64> {
    let s = c64::new(0.0, w);
    let mut out = Vec::with_capacity(2 * poles.len());
    for p in poles {
        let a = (s - p).inv();
        if p.im > 0.0 {
            let b = (s - p.conj()).inv();
            out.extend([a + b, (a - b) * c64::new(0.0, 1.0)]);
        } else {
            out.push(a);
        }
    }
    out
}

fn order_of(poles: &[c64]) -> usize {
    poles.iter().map(|p| if p.im > 0.0 { 2 } else { 1 }).sum()
}

/// The real matrix whose eigenvalues are `poles`, times 1, and what goes in.
fn blocks(poles: &[c64]) -> (Vec<Vec<f64>>, Vec<f64>) {
    let n = order_of(poles);
    let (mut a, mut b) = (vec![vec![0.0; n]; n], vec![0.0; n]);
    let mut i = 0;
    for p in poles {
        a[i][i] = p.re;
        if p.im > 0.0 {
            (a[i][i + 1], a[i + 1][i], a[i + 1][i + 1]) = (p.im, -p.im, p.re);
            b[i] = 2.0;
            i += 2;
        } else {
            b[i] = 1.0;
            i += 1;
        }
    }
    (a, b)
}

fn eigenvalues(a: &[Vec<f64>]) -> Option<Vec<c64>> {
    let n = a.len();
    let m = Mat::from_fn(n, n, |i, j| a[i][j]);
    m.eigenvalues().ok()
}

/// Samples of one entry over the frequency, all with real and imaginary part.
fn columns(all: &[Vec<c64>], k: usize) -> Vec<f64> {
    let each = all.iter().map(|row| row[k]);
    each.clone()
        .map(|v| v.re)
        .chain(each.map(|v| v.im))
        .collect()
}

struct Samples<'a> {
    /// Over the highest one.
    at: Vec<f64>,
    all: &'a [(f64, Matrix)],
}

impl Samples<'_> {
    fn entries(&self) -> usize {
        self.all[0].1.values.len()
    }

    fn values(&self, entry: usize) -> impl Iterator<Item = c64> + '_ {
        self.all.iter().map(move |p| p.1.values[entry])
    }

    /// Better poles, and by how much the sum they come from still is not 1.
    fn moved(&self, poles: &[c64]) -> Option<(Vec<c64>, f64)> {
        let n = order_of(poles);
        let basis: Vec<Vec<c64>> = self.at.iter().map(|w| parts(poles, *w)).collect();
        // Of each entry only what it says of the common numbers is kept.
        let mut common = vec![Vec::new(); n + 1];
        for e in 0..self.entries() {
            let rows: Vec<Vec<c64>> = (basis.iter().zip(self.values(e)))
                .map(|(b, h)| {
                    let mut row = b.clone();
                    row.push(c64::new(1.0, 0.0));
                    row.extend(b.iter().map(|b| -h * b));
                    row.push(h);
                    row
                })
                .collect();
            let mut own: Vec<Vec<f64>> = (0..2 * n + 2).map(|k| columns(&rows, k)).collect();
            triangle(&mut own, 2 * n + 1);
            let last = own[0].len().min(2 * n + 2);
            for (c, own) in common.iter_mut().zip(&own[n + 1..]) {
                c.extend(&own[n + 1..last]);
            }
        }
        let c = nearest(common);
        let off = basis.iter().map(|b| {
            let sum = b.iter().zip(&c).fold(NOTHING, |s, (b, c)| s + *b * *c);
            sum.norm()
        });
        let off = off.fold(0.0, kangal_field::larger);
        let (mut a, b) = blocks(poles);
        for (row, b) in a.iter_mut().zip(&b) {
            row.iter_mut().zip(&c).for_each(|(v, c)| *v -= b * c);
        }
        let mut next = Vec::new();
        for p in eigenvalues(&a)? {
            // What would grow in time is turned to die out.
            let p = c64::new(-p.re.abs().max(1e-9 * p.norm()), p.im);
            if p.im.abs() <= 1e-9 * p.norm() {
                next.push(c64::new(p.re, 0.0));
            } else if p.im > 0.0 {
                next.push(p);
            }
        }
        Some((next, off))
    }

    /// The numbers of each entry with these poles, the constant last, and the
    /// largest error.
    fn held(&self, poles: &[c64]) -> (Vec<Vec<f64>>, f64) {
        let mut rows: Vec<Vec<c64>> = self.at.iter().map(|w| parts(poles, *w)).collect();
        rows.iter_mut().for_each(|r| r.push(c64::new(1.0, 0.0)));
        let count = rows[0].len();
        let mut rest = 0.0f64;
        let mut all = Vec::with_capacity(self.entries());
        for e in 0..self.entries() {
            let mut own: Vec<Vec<f64>> = (0..count).map(|k| columns(&rows, k)).collect();
            let wanted: Vec<c64> = self.values(e).collect();
            let halves = wanted.iter().map(|v| v.re);
            own.push(halves.chain(wanted.iter().map(|v| v.im)).collect());
            let r = nearest(own);
            for (row, v) in rows.iter().zip(&wanted) {
                let sum = row.iter().zip(&r).fold(NOTHING, |s, (b, r)| s + *b * *r);
                rest = kangal_field::larger(rest, (sum - v).norm());
            }
            all.push(r);
        }
        (all, rest)
    }
}

/// `C (s - A)⁻¹ B + D` of a table of `ports` ports.
struct Model {
    ports: usize,
    poles: Vec<c64>,
    /// By rows of the table: of each entry its numbers, the constant last.
    numbers: Vec<Vec<f64>>,
}

impl Model {
    fn at(&self, w: f64) -> Matrix {
        let basis = parts(&self.poles, w);
        Matrix::of(self.ports, |i, j| {
            let own = &self.numbers[i * self.ports + j];
            let first = c64::new(own[basis.len()], 0.0);
            basis.iter().zip(own).fold(first, |s, (b, r)| s + *b * *r)
        })
    }

    /// The frequencies at which it sends out as much as goes in, rising.
    fn even(&self) -> Option<Vec<f64>> {
        let p = self.ports;
        let (a, b) = blocks(&self.poles);
        let n = b.len();
        let d = |i: usize, j: usize| self.numbers[i * p + j][n];
        let real = |f: &dyn Fn(usize, usize) -> f64| Matrix::of(p, |i, j| c64::new(f(i, j), 0.0));
        let one = |i: usize, j: usize| f64::from(u8::from(i == j));
        let square = |i, j| -> f64 { (0..p).map(|k| d(k, i) * d(k, j)).sum() };
        let q = real(&|i, j| one(i, j) - square(i, j)).inverse()?;
        let q = |i: usize, j: usize| q.at(i, j).re;
        // Q Dᵀ and 1 + D Q Dᵀ.
        let qd = |i: usize, j: usize| -> f64 { (0..p).map(|k| q(i, k) * d(j, k)).sum() };
        let dqd = |i: usize, j: usize| -> f64 {
            one(i, j) + (0..p).map(|k| d(i, k) * qd(k, j)).sum::<f64>()
        };
        // State `s` of the poles that port `j` drives is number `j n + s`.
        let c = |i: usize, j: usize, s: usize| self.numbers[i * p + j][s];
        let m = n * p;
        let mut h = vec![vec![0.0; 2 * m]; 2 * m];
        for (x, y) in (0..m).flat_map(|x| (0..m).map(move |y| (x, y))) {
            let ((i, s), (j, t)) = ((x / n, x % n), (y / n, y % n));
            let own = if i == j { a[s][t] } else { 0.0 };
            let fed: f64 = (0..p).map(|k| qd(i, k) * c(k, j, t)).sum();
            let left = own + b[s] * fed;
            h[x][y] = left;
            h[m + y][m + x] = -left;
            h[x][m + y] = b[s] * q(i, j) * b[t];
            let both = (0..p).flat_map(|k| (0..p).map(move |l| (k, l)));
            let both = both.map(|(k, l)| c(k, i, s) * dqd(k, l) * c(l, j, t));
            h[m + x][y] = -both.sum::<f64>();
        }
        let mut out: Vec<f64> = (eigenvalues(&h)?.iter())
            .filter(|v| v.im > 0.0 && v.re.abs() < 1e-5 * v.norm())
            .map(|v| v.im)
            .filter(|w| (largest_out(&self.at(*w)) - 1.0).abs() < 1e-3)
            .collect();
        out.sort_by(f64::total_cmp);
        Some(out)
    }

    /// Where it sends out the most, when that is more than goes in.
    fn loudest(&self) -> Option<(f64, f64)> {
        let n = order_of(&self.poles);
        let rest = Matrix::of(self.ports, |i, j| {
            c64::new(self.numbers[i * self.ports + j][n], 0.0)
        });
        let far = largest_out(&rest);
        if far >= 1.0 {
            return Some((f64::INFINITY, far));
        }
        let mut ends = vec![0.0];
        ends.extend(self.even()?);
        let last = 10.0 * ends.last().copied().unwrap_or(0.0).max(1.0);
        ends.push(last);
        let mut best = (0.0, 0.0);
        for w in ends.windows(2) {
            for i in 0..=100 {
                let at = w[0] + (w[1] - w[0]) * f64::from(i) / 100.0;
                let out = largest_out(&self.at(at));
                if out > best.1 {
                    best = (at, out);
                }
            }
        }
        (best.1 > 1.0 + SILENT).then_some(best)
    }
}

/// The least poles, from four on and at most `most`, with which no entry is
/// off by more than `wish`; else the best that was found. `points`: Hz, and the
/// parameters.
pub fn fit(points: &[(f64, Matrix)], wish: f64, most: usize) -> Option<Fit> {
    let highest = points.last()?.0;
    let lowest = points.first()?.0;
    let rising = points.windows(2).all(|w| w[0].0 < w[1].0);
    if points.len() < 8 || !rising || !(lowest >= 0.0) {
        return None;
    }
    let samples = Samples {
        at: points.iter().map(|p| p.0 / highest).collect(),
        all: points,
    };
    let from = (lowest / highest).max(1e-3);
    let mut best: Option<(f64, Vec<c64>, Vec<Vec<f64>>)> = None;
    let mut order = 4;
    // More numbers than samples say nothing.
    while order <= most && 2 * order + 2 <= 2 * points.len() {
        let pairs = order / 2;
        let place = |i: usize| {
            let t = i as f64 / (pairs - 1) as f64;
            let w = match from < 1e-2 {
                true => from.powf(1.0 - t),
                false => from + (1.0 - from) * t,
            };
            c64::new(-0.01 * w, w)
        };
        let mut poles: Vec<c64> = (0..pairs).map(place).collect();
        for _ in 0..ROUNDS {
            let Some((next, off)) = samples.moved(&poles) else {
                break;
            };
            poles = next;
            if off < 1e-6 {
                break;
            }
        }
        let (numbers, rest) = samples.held(&poles);
        if best.as_ref().is_none_or(|b| rest < b.0) {
            best = Some((rest, poles, numbers));
        }
        if rest <= wish {
            break;
        }
        order += 2;
    }
    let (rest, poles, numbers) = best?;
    let model = Model {
        ports: points[0].1.size,
        poles,
        numbers,
    };
    let loudest = model.loudest().map(|(w, out)| (w * highest, out));
    Some(Fit {
        order: order_of(&model.poles),
        rest,
        loudest,
        poles: (model.poles.iter()).map(|p| p * (TAU * highest)).collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pair at -1 ± 10j that swings over 1 between 9.519932 and 10.595505,
    /// most by 1.135113.
    #[test]
    fn a_thing_that_sends_out_more_is_found() {
        let model = Model {
            ports: 1,
            poles: vec![c64::new(-1.0, 10.0)],
            numbers: vec![vec![1.08, 0.0, 0.05]],
        };
        let even = model.even().unwrap();
        assert_eq!(even.len(), 2, "{even:?}");
        assert!((even[0] - 9.519_932).abs() < 1e-5 && (even[1] - 10.595_505).abs() < 1e-5);
        let (_, most) = model.loudest().unwrap();
        assert!((most - 1.135_113).abs() < 1e-4, "{most}");
    }

    /// Known poles from 0.1 to 10 Grad/s come back.
    #[test]
    fn known_poles_come_back() {
        let pair = |a: f64, b: f64, r: c64| (c64::new(a, b), r);
        let known = [
            pair(-1e8, 2e9, c64::new(4e8, 1e8)),
            pair(-3e8, 7e9, c64::new(-6e8, 3e8)),
        ];
        let value = |w: f64| {
            let s = c64::new(0.0, w);
            let real = c64::new(1e9, 0.0) / (s + 5e9) + 0.1;
            known.iter().fold(real, |sum, (p, r)| {
                sum + *r / (s - *p) + r.conj() / (s - p.conj())
            })
        };
        let points: Vec<(f64, Matrix)> = (0..201)
            .map(|i| 1e8 + (1e10 - 1e8) * f64::from(i) / 200.0)
            .map(|w| (w / TAU, Matrix::of(1, |_, _| value(w))))
            .collect();
        let made = fit(&points, 1e-6, 10).unwrap();
        assert!(made.rest < 1e-6, "{}", made.rest);
        for (p, _) in known {
            let near = made.poles.iter().map(|q| (*q - p).norm() / p.norm());
            assert!(near.fold(f64::MAX, f64::min) < 1e-4, "{:?}", made.poles);
        }
    }
}
