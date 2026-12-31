// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fewer control points within a tolerance that is sure.
//!
//! Knots are taken out in batches and the net fitted anew, always against the
//! net as it was. Putting the knots back into the fitted net gives a net of the
//! old size; the two curves differ by a spline with the differences of the nets
//! on the old knots, and a spline lies in the hull of its points. The largest
//! difference of two points is therefore a bound of the distance everywhere, not
//! a sample of it.

use super::shape::{hom_of, net_lines, surface_from_lines, Hom, ShapeError};
use super::{BsplineCurve, BsplineError, BsplineSurface};
use glam::DVec3;

/// Curves over one knot vector, as homogeneous control points: the rows of a
/// surface, or of several that share their borders.
#[derive(Clone, Debug)]
pub struct Lines {
    pub degree: usize,
    pub knots: Vec<f64>,
    pub points: Vec<Vec<[f64; 4]>>,
}

/// What [`lighter`] made.
#[derive(Clone, Debug)]
pub struct Lighter {
    pub lines: Lines,
    /// How many knots went.
    pub removed: usize,
    /// No place of any line has moved further, mm.
    pub bound: f64,
}

/// The control points after `t` is put into `knots`: `x` once more.
fn inserted<const D: usize>(knots: &[f64], p: usize, x: &[[f64; D]], t: f64) -> Vec<[f64; D]> {
    let k = knots.partition_point(|&u| u <= t) - 1;
    (0..=x.len())
        .map(|i| {
            if i + p <= k {
                x[i]
            } else if i > k {
                x[i - 1]
            } else {
                let a = (t - knots[i]) / (knots[i + p] - knots[i]);
                std::array::from_fn(|c| (1.0 - a) * x[i - 1][c] + a * x[i][c])
            }
        })
        .collect()
}

/// The rows of the matrix that takes a net over `coarse` to one over `fine`
/// (`coarse` with more knots), each from its first number that is not 0.
fn refinement(coarse: &[f64], fine: &[f64], p: usize) -> Vec<(usize, Vec<f64>)> {
    let n = coarse.len() - p - 1;
    let mut rows: Vec<Vec<f64>> = (0..n)
        .map(|i| (0..n).map(|j| f64::from(u8::from(i == j))).collect())
        .collect();
    let mut knots = coarse.to_vec();
    let mut at = 0;
    for &t in fine {
        if knots.get(at) == Some(&t) {
            at += 1;
            continue;
        }
        let k = knots.partition_point(|&u| u <= t) - 1;
        // Only the rows of the span change; one more stands in their place.
        let mixed: Vec<Vec<f64>> = (k + 1 - p..=k)
            .map(|i| {
                let a = (t - knots[i]) / (knots[i + p] - knots[i]);
                (rows[i - 1].iter().zip(&rows[i]))
                    .map(|(x, y)| (1.0 - a) * x + a * y)
                    .collect()
            })
            .collect();
        rows.splice(k + 1 - p..k, mixed);
        knots.insert(k + 1, t);
        at += 1;
    }
    (rows.into_iter())
        .map(|row| {
            let first = row.iter().position(|x| *x != 0.0).unwrap_or(0);
            let last = row.iter().rposition(|x| *x != 0.0).unwrap_or(0);
            (first, row[first..=last].to_vec())
        })
        .collect()
}

/// The lower triangle of the root of a symmetric positive matrix with `band`
/// diagonals beside the middle one, in place.
fn root(a: &mut [Vec<f64>], band: usize) -> Option<()> {
    for i in 0..a.len() {
        let first = i.saturating_sub(band);
        for j in first..=i {
            let sum: f64 = (first..j).map(|k| a[i][k] * a[j][k]).sum();
            let v = a[i][j] - sum;
            if i == j {
                if v <= 1e-14 {
                    return None;
                }
                a[i][i] = v.sqrt();
            } else {
                a[i][j] = v / a[j][j];
            }
        }
    }
    Some(())
}

/// The net over the coarse knots nearest `line` by least squares, its ends and
/// end slopes held, and the largest difference of the points put back.
struct Fit {
    rows: Vec<(usize, Vec<f64>)>,
    /// Points of the coarse net.
    count: usize,
    /// The points held at each end.
    held: usize,
    /// How far the second point stands as a share of the old one's way.
    slope: [f64; 2],
    root: Vec<Vec<f64>>,
    band: usize,
}

impl Fit {
    fn new(coarse: &[f64], fine: &[f64], p: usize) -> Option<Fit> {
        let rows = refinement(coarse, fine, p);
        let m = coarse.len() - p - 1;
        let held = if p > 1 && m >= 4 { 2 } else { 1 };
        let step = |k: &[f64], first: bool| {
            if first {
                k[p + 1] - k[1]
            } else {
                k[k.len() - 2] - k[k.len() - p - 2]
            }
        };
        let slope = [true, false].map(|e| step(coarse, e) / step(fine, e));
        let free = m.checked_sub(2 * held)?;
        let mut a = vec![vec![0.0; free]; free];
        let inner = held..held + free;
        for (first, row) in &rows {
            for (i, x) in (*first..).zip(row).filter(|(i, _)| inner.contains(i)) {
                for (j, y) in (*first..=i).zip(row).filter(|(j, _)| inner.contains(j)) {
                    a[i - held][j - held] += x * y;
                }
            }
        }
        root(&mut a, p)?;
        Some(Fit {
            rows,
            count: m,
            held,
            slope,
            root: a,
            band: p,
        })
    }

    fn net(&self, line: &[Hom]) -> Vec<Hom> {
        let (n, m) = (line.len(), self.count);
        let mut q = vec![[0.0; 4]; m];
        q[0] = line[0];
        q[m - 1] = line[n - 1];
        if self.held == 2 {
            let toward = |a: Hom, b: Hom, s: f64| -> Hom {
                std::array::from_fn(|c| a[c] + (b[c] - a[c]) * s)
            };
            q[1] = toward(line[0], line[1], self.slope[0]);
            q[m - 2] = toward(line[n - 1], line[n - 2], self.slope[1]);
        }
        let free = m - 2 * self.held;
        let inner = self.held..self.held + free;
        for c in 0..4 {
            let mut b = vec![0.0; free];
            for ((first, row), p) in self.rows.iter().zip(line) {
                let known: f64 = (*first..)
                    .zip(row)
                    .filter(|(j, _)| !inner.contains(j))
                    .map(|(j, x)| x * q[j][c])
                    .sum();
                for (i, x) in (*first..).zip(row).filter(|(i, _)| inner.contains(i)) {
                    b[i - self.held] += x * (p[c] - known);
                }
            }
            for i in 0..free {
                let before = i.saturating_sub(self.band)..i;
                let sum: f64 = before.map(|k| self.root[i][k] * b[k]).sum();
                b[i] = (b[i] - sum) / self.root[i][i];
            }
            for i in (0..free).rev() {
                let after = i + 1..free.min(i + self.band + 1);
                let sum: f64 = after.map(|k| self.root[k][i] * b[k]).sum();
                b[i] = (b[i] - sum) / self.root[i][i];
            }
            for (i, b) in b.into_iter().enumerate() {
                q[self.held + i][c] = b;
            }
        }
        q
    }

    /// The bound of the distance of the curve of `q` from that of `line`.
    fn bound(&self, line: &[Hom], q: &[Hom]) -> f64 {
        let (mut place, mut weight, mut far) = (0.0f64, 0.0f64, 0.0f64);
        let mut least = f64::INFINITY;
        for ((first, row), p) in self.rows.iter().zip(line) {
            let back: Hom =
                std::array::from_fn(|c| row.iter().zip(&q[*first..]).map(|(a, q)| a * q[c]).sum());
            let d: Hom = std::array::from_fn(|c| back[c] - p[c]);
            place = place.max(DVec3::new(d[0], d[1], d[2]).length());
            weight = weight.max(d[3].abs());
            far = far.max(DVec3::new(p[0], p[1], p[2]).length() / p[3]);
            least = least.min(back[3]);
        }
        if least <= 0.0 {
            return f64::INFINITY;
        }
        // Without weights the second part is rounding times the distance from
        // the origin: none.
        let weight = if weight <= 1e-14 { 0.0 } else { weight };
        (place + far * weight) / least
    }
}

/// How much the lines need the last of the knots at `r`: how far their points
/// move when it is taken out and put back; and the lines without it.
fn need(lines: &Lines, r: usize) -> Option<(f64, Lines)> {
    let (p, knots) = (lines.degree, &lines.knots);
    let mut worst = 0.0f64;
    let mut left = knots.clone();
    left.remove(r);
    let mut points = Vec::with_capacity(lines.points.len());
    for line in &lines.points {
        let (_, q) = super::shape::remove_once(knots, p, line, r)?;
        for (a, b) in inserted(&left, p, &q, knots[r]).iter().zip(line) {
            let d = (0..4).map(|c| (a[c] - b[c]).powi(2)).sum::<f64>();
            worst = worst.max(d.sqrt());
        }
        points.push(q);
    }
    let without = Lines {
        degree: p,
        knots: left,
        points,
    };
    Some((worst, without))
}

/// The lines with as many inner knots taken out as leave every one of them
/// within `tolerance` of what it was; as they are when none can go.
pub fn lighter(lines: &Lines, tolerance: f64) -> Lighter {
    let same = || Lighter {
        lines: lines.clone(),
        removed: 0,
        bound: 0.0,
    };
    let p = lines.degree;
    let n = lines.points.first().map_or(0, Vec::len);
    if !(tolerance > 0.0) || p == 0 || n <= p + 1 || lines.knots.len() != n + p + 1 {
        return same();
    }
    // The need of every inner knot, one after the other where several meet.
    let mut needs: Vec<(f64, usize)> = Vec::new();
    let mut r = p + 1;
    while r < n {
        let last = r
            + (lines.knots[r..n]
                .iter()
                .take_while(|k| **k == lines.knots[r]))
            .count()
            - 1;
        let mut now = lines.clone();
        let mut sum = 0.0;
        for at in (r..=last).rev() {
            match need(&now, at) {
                Some((x, left)) if x.is_finite() => {
                    sum += x;
                    needs.push((sum, at));
                    now = left;
                }
                _ => break,
            }
        }
        r = last + 1;
    }
    needs.sort_by(|a, b| a.0.total_cmp(&b.0));
    // What is left when the first `k` of them are gone.
    let without = |gone: &[usize]| {
        let kept = lines.knots.iter().enumerate();
        let kept = kept.filter(|(i, _)| !gone.contains(i)).map(|(_, k)| *k);
        let coarse: Vec<f64> = kept.collect();
        let fit = Fit::new(&coarse, &lines.knots, p)?;
        let points: Vec<Vec<Hom>> = lines.points.iter().map(|l| fit.net(l)).collect();
        let bounds = lines
            .points
            .iter()
            .zip(&points)
            .map(|(l, q)| fit.bound(l, q));
        let bound = bounds.fold(0.0, f64::max);
        (bound <= tolerance).then_some(Lighter {
            lines: Lines {
                degree: p,
                knots: coarse,
                points,
            },
            removed: gone.len(),
            bound,
        })
    };
    // Batches, halved when they fail; a second go over what was left.
    let mut gone: Vec<usize> = Vec::new();
    let mut best = same();
    let mut left: Vec<usize> = needs.into_iter().map(|x| x.1).collect();
    for _ in 0..2 {
        let mut at = 0;
        let mut batch = left.len();
        while at < left.len() && batch > 0 {
            let take = batch.min(left.len() - at);
            let mut tried = gone.clone();
            tried.extend(&left[at..at + take]);
            match without(&tried) {
                Some(made) => {
                    best = made;
                    gone = tried;
                    at += take;
                }
                None if take == 1 => at += 1,
                None => batch = take / 2,
            }
        }
        left.retain(|k| !gone.contains(k));
    }
    best
}

/// `curve` with fewer control points within `tolerance`, and the bound of how
/// far it lies from what it was. A closed periodic curve is opened first.
pub fn lighter_curve(
    curve: &BsplineCurve,
    tolerance: f64,
) -> Result<(BsplineCurve, f64), BsplineError> {
    let c = curve.to_clamped();
    let net = (0..c.points().len()).map(|i| hom_of(c.points()[i], c.weight(i)));
    let made = lighter(
        &Lines {
            degree: c.degree(),
            knots: c.knots().to_vec(),
            points: vec![net.collect()],
        },
        tolerance,
    );
    if made.removed == 0 {
        return Ok((c, 0.0));
    }
    let q = &made.lines.points[0];
    let weights: Vec<f64> = q.iter().map(|h| h[3]).collect();
    let points: Vec<DVec3> = (q.iter())
        .map(|h| DVec3::new(h[0], h[1], h[2]) / h[3])
        .collect();
    let weights = c.is_rational().then_some(weights);
    BsplineCurve::new(c.degree(), made.lines.knots, points, weights).map(|c| (c, made.bound))
}

/// The net of `s` along `dir` (0 = u, 1 = v), one line per point across.
pub fn lines_of(s: &BsplineSurface, dir: usize) -> Lines {
    Lines {
        degree: s.degree()[dir],
        knots: s.knots(dir).to_vec(),
        points: net_lines(s, dir),
    }
}

/// `s` with its net along `dir` replaced.
pub fn with_lines(
    s: &BsplineSurface,
    dir: usize,
    lines: &Lines,
) -> Result<BsplineSurface, ShapeError> {
    surface_from_lines(s, dir, lines.degree, lines.knots.clone(), &lines.points)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bspline::Interpolation;

    #[test]
    fn knots_that_carry_nothing_go_all() {
        // One cubic with twelve knots put into it.
        let c = BsplineCurve::new(
            3,
            vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
            vec![
                DVec3::ZERO,
                DVec3::new(10.0, 20.0, 0.0),
                DVec3::new(30.0, -5.0, 8.0),
                DVec3::new(40.0, 0.0, 0.0),
            ],
            None,
        )
        .unwrap();
        let mut full = c.clone();
        for k in 1..=12 {
            full = full.insert_knot(f64::from(k) / 13.0, 1).unwrap();
        }
        assert_eq!(full.points().len(), 16);
        let (light, bound) = lighter_curve(&full, 1e-9).unwrap();
        assert_eq!(light.points().len(), 4);
        assert!(bound <= 1e-9);
        for (a, b) in light.points().iter().zip(c.points()) {
            assert!(a.distance(*b) < 1e-9);
        }
    }

    #[test]
    fn a_dense_circle_gets_light_within_its_bound() {
        let at = |t: f64| DVec3::new(50.0 * t.cos(), 50.0 * t.sin(), 0.0);
        let points: Vec<DVec3> = (0..=200).map(|k| at(f64::from(k) / 200.0 * 6.0)).collect();
        let dense = BsplineCurve::interpolate(&points, &Interpolation::default()).unwrap();
        let mut before = usize::MAX;
        for tolerance in [1e-4, 1e-3, 1e-2] {
            let (light, bound) = lighter_curve(&dense, tolerance).unwrap();
            assert!(bound > 0.0 && bound <= tolerance, "{bound}");
            assert!(light.points().len() < before, "{}", light.points().len());
            before = light.points().len();
            let [a, b] = dense.domain();
            for k in 0..=1000 {
                let t = a + (b - a) * f64::from(k) / 1000.0;
                let off = light.eval(t).distance(dense.eval(t));
                assert!(off <= bound + 1e-12, "{off} over {bound}");
            }
            // Ends and end slopes are held.
            assert!(light.start().distance(dense.start()) < 1e-12);
            assert!(light.start_tangent().distance(dense.start_tangent()) < 1e-6);
        }
        assert!(before < 60, "{before}");
    }

    #[test]
    fn a_corner_stays() {
        let c = BsplineCurve::new(
            1,
            vec![0.0, 0.0, 1.0, 2.0, 3.0, 3.0],
            vec![
                DVec3::ZERO,
                DVec3::X * 10.0,
                DVec3::X * 20.0,
                DVec3::new(20.0, 10.0, 0.0),
            ],
            None,
        )
        .unwrap();
        let (light, _) = lighter_curve(&c, 0.01).unwrap();
        // The even joint goes, the corner does not.
        assert_eq!(light.points().len(), 3);
        assert!(light.points()[1].distance(DVec3::X * 20.0) < 1e-9);
    }
}
