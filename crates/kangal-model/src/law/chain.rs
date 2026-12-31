// SPDX-License-Identifier: AGPL-3.0-or-later
//! A chain of curve pieces by arc length, and the law offset of Parallel
//! Curve along it (docs/design/curve-laws.md).

use super::*;

/// Intervals a piece's length is integrated over.
const INTERVALS: usize = 64;

/// Curve pieces in order with their arc lengths.
pub struct Chain {
    pieces: Vec<Piece>,
    /// Per piece, the length from the chain's start to the start of each
    /// interval, and at the end.
    table: Vec<Vec<f64>>,
}

/// The length of `c` from `a` to `b` (5-point Gauss).
fn arc(c: &Curve, a: f64, b: f64) -> f64 {
    const G: [(f64, f64); 5] = [
        (-0.906_179_845_938_664, 0.236_926_885_056_189),
        (-0.538_469_310_105_683, 0.478_628_670_499_366),
        (0.0, 0.568_888_888_888_889),
        (0.538_469_310_105_683, 0.478_628_670_499_366),
        (0.906_179_845_938_664, 0.236_926_885_056_189),
    ];
    let (m, h) = ((a + b) / 2.0, (b - a) / 2.0);
    G.iter().map(|(x, w)| w * c.speed(m + h * x)).sum::<f64>() * h.abs()
}

impl Chain {
    /// The curves of `r`, each piece starting where the one before ends.
    pub fn gather(
        doc: &Document,
        built: &Build,
        body_of: BodyOf,
        r: &Reference,
    ) -> Result<Chain, Failure> {
        let mut geo = Geo::default();
        wf::gather(doc, built, body_of, r, &mut geo)?;
        if geo.curves.is_empty() || !geo.points.is_empty() || geo.has_surfaces() {
            return Err("err_gsd_parallel_curve".into());
        }
        Chain::new(geo.curves)
    }

    pub fn new(pieces: Vec<Piece>) -> Result<Chain, Failure> {
        let joined = pieces.windows(2).all(|w| {
            let (a, [_, e]) = &w[0];
            let (b, [s, _]) = &w[1];
            a.eval(*e).distance(b.eval(*s)) <= 1e-6 * (1.0 + a.eval(*e).length())
        });
        if !joined {
            return Err("err_gsd_parallel_chain".into());
        }
        let mut total = 0.0;
        let table = pieces
            .iter()
            .map(|(c, [a, b])| {
                let mut row = vec![total];
                for k in 0..INTERVALS {
                    let t = |k: usize| a + (b - a) * k as f64 / INTERVALS as f64;
                    total += arc(c, t(k), t(k + 1));
                    row.push(total);
                }
                row
            })
            .collect();
        Ok(Chain { pieces, table })
    }

    pub fn length(&self) -> f64 {
        self.table
            .last()
            .and_then(|r| r.last())
            .copied()
            .unwrap_or(0.0)
    }

    pub fn closed(&self) -> bool {
        let (Some((a, [s, _])), Some((b, [_, e]))) = (self.pieces.first(), self.pieces.last())
        else {
            return false;
        };
        a.eval(*s).distance(b.eval(*e)) <= 1e-6 * (1.0 + a.eval(*s).length())
    }

    /// The pieces' joints are tangent (and the closing one of a closed
    /// chain).
    pub fn smooth(&self) -> bool {
        let n = self.pieces.len();
        let joints = if self.closed() {
            n
        } else {
            n.saturating_sub(1)
        };
        (0..joints).all(|k| {
            let (a, [_, e]) = &self.pieces[k];
            let (b, [s, _]) = &self.pieces[(k + 1) % n];
            let (u, v) = (a.d1(*e).normalize_or_zero(), b.d1(*s).normalize_or_zero());
            u.dot(v) > 1.0 - 1e-6
        })
    }

    /// The joints of a [`Chain::smooth`] chain keep the curvature too, as a
    /// shape carried along the chain needs it.
    pub fn bends_on(&self) -> bool {
        let n = self.pieces.len();
        let bend = |c: &Curve, t: f64| {
            let (d1, d2) = (c.d1(t), c.d2(t));
            let dir = d1.normalize_or_zero();
            (d2 - dir * d2.dot(dir)) / d1.length_squared().max(1e-24)
        };
        let joints = if self.closed() {
            n
        } else {
            n.saturating_sub(1)
        };
        self.smooth()
            && (0..joints).all(|k| {
                let (a, [_, e]) = &self.pieces[k];
                let (b, [s, _]) = &self.pieces[(k + 1) % n];
                (bend(a, *e) - bend(b, *s)).length() * self.length() < 1e-3
            })
    }

    /// The length at the place of the chain nearest `p`.
    pub fn nearest(&self, p: DVec3) -> f64 {
        let mut best = (f64::INFINITY, 0.0);
        for ((c, [a, b]), row) in self.pieces.iter().zip(&self.table) {
            let t = c.project_in(p, *a, *b);
            let d = c.eval(t).distance(p);
            if d < best.0 {
                let at = (t - a) / (b - a) * INTERVALS as f64;
                let k = (at.max(0.0) as usize).min(INTERVALS - 1);
                let from = a + (b - a) * k as f64 / INTERVALS as f64;
                best = (d, row[k] + arc(c, from, t));
            }
        }
        best.1
    }

    /// The point, the first and second derivatives at length `s`.
    pub fn at(&self, s: f64) -> (DVec3, DVec3, DVec3) {
        let s = s.clamp(0.0, self.length());
        let i = self
            .table
            .iter()
            .position(|row| s <= row[INTERVALS])
            .unwrap_or(self.table.len() - 1);
        let (c, [a, b]) = &self.pieces[i];
        let row = &self.table[i];
        let k = row
            .partition_point(|&v| v < s)
            .saturating_sub(1)
            .min(INTERVALS - 1);
        let t = |k: usize| a + (b - a) * k as f64 / INTERVALS as f64;
        let (lo, hi) = (t(k), t(k + 1));
        let mut x = lo + (hi - lo) * (s - row[k]) / (row[k + 1] - row[k]).max(1e-12);
        for _ in 0..8 {
            let speed = c.speed(x);
            if speed <= 1e-12 {
                break;
            }
            let err = row[k] + arc(c, lo, x) - s;
            x = (x - err / speed).clamp(lo, hi);
        }
        (c.eval(x), c.d1(x), c.d2(x))
    }
}

// ---- Parallel Curve with a law ------------------------------------------------

/// Sample points of a law offset.
const LAW_SAMPLES: usize = 160;

/// The offset of `chain` in the plane of unit normal `n`, its distance
/// given by `law` over the chain's length (`0..1`), `sign` -1 reversed. The
/// side is the one a constant Parallel Curve takes.
pub fn law_parallel(
    chain: &Chain,
    n: DVec3,
    origin: DVec3,
    sign: f64,
    law: &FormulaFn,
) -> Result<Vec<Piece>, Failure> {
    let length = chain.length();
    for k in 0..=16 {
        let p = chain.at(length * f64::from(k) / 16.0).0;
        if (p - origin).dot(n).abs() > 1e-6 * (1.0 + length) {
            return Err("err_gsd_parallel_off_support".into());
        }
    }
    if !chain.smooth() {
        return Err("err_law_parallel_corner".into());
    }
    let d = |x: f64| -> Result<f64, Failure> { Ok(sign * law(x).map_err(formula_failed)?) };
    let at = |x: f64| -> Result<(DVec3, DVec3), Failure> {
        let (p, d1, d2) = chain.at(x * length);
        let t = d1.normalize_or_zero();
        let side = n.cross(t);
        let dist = d(x)?;
        // Where the offset passes the centre of curvature it folds back.
        let curvature = (d2 - t * d2.dot(t)).dot(side) / d1.length_squared().max(1e-24);
        if 1.0 - dist * curvature <= 1e-6 {
            return Err("err_gsd_parallel_too_far".into());
        }
        let h = 1e-5;
        let (a, b) = ((x - h).max(0.0), (x + h).min(1.0));
        let slope = (d(b)? - d(a)?) / ((b - a) * length);
        let tangent = t * (1.0 - dist * curvature) + side * slope;
        Ok((p + side * dist, tangent))
    };
    let closed = chain.closed() && (d(0.0)? - d(1.0)?).abs() <= kangal_kernel::tol::LINEAR;
    let count = if closed { LAW_SAMPLES } else { LAW_SAMPLES + 1 };
    let points = (0..count)
        .map(|k| at(k as f64 / LAW_SAMPLES as f64).map(|p| p.0))
        .collect::<Result<Vec<_>, _>>()?;
    let opts = kangal_kernel::bspline::Interpolation {
        closed,
        start_tangent: if closed { None } else { Some(at(0.0)?.1) },
        end_tangent: if closed { None } else { Some(at(1.0)?.1) },
        ..Default::default()
    };
    let curve = BsplineCurve::interpolate(&points, &opts).map_err(|e| Failure {
        key: "err_gsd_failed",
        detail: Some(Detail::raw(e.to_string())),
    })?;
    let range = curve.domain();
    Ok(vec![(Curve::Bspline(Arc::new(curve)), range)])
}
