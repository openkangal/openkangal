// SPDX-License-Identifier: AGPL-3.0-or-later
//! The general intersection curve: a marched polyline skeleton with both
//! surfaces' parameters, evaluated exactly by refinement
//! (docs/design/intersections.md §5).
//!
//! The polyline is only a skeleton. [`MarchedCurve::eval`] interpolates it
//! and projects the point back onto **both** surfaces ([`refine_point`]),
//! inside the plane through the interpolated point perpendicular to the
//! chord, so every evaluation lies on both surfaces to ~1e-12 mm whatever the
//! spacing of the skeleton, and the map `t ↦ point` is continuous and
//! monotone. The parameter is the chord length of the skeleton (close to
//! arc length).

use super::signed_distance;
use super::{Aabb, IsectError};
use crate::surface::Surface;
use crate::tol;
use glam::{DVec2, DVec3};

/// How a marched curve ends.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum End {
    /// The curve is a closed loop (both ends are the same point).
    Closed,
    /// The curve leaves the region of interest here.
    Region,
    /// The curve ends at a junction point (a tangent point of the two
    /// surfaces where branches meet, or a cone apex).
    Point(DVec3),
}

#[derive(Clone, Debug, PartialEq)]
pub struct MarchedCurve {
    pub a: Surface,
    pub b: Surface,
    /// Skeleton points, on both surfaces. For a closed curve the last point
    /// equals the first.
    pub points: Vec<DVec3>,
    /// Parameters of the points on `a` and `b`, unwrapped along the curve
    /// (continuous across seams; at a pole `u` is taken from the neighbour).
    pub uv_a: Vec<DVec2>,
    pub uv_b: Vec<DVec2>,
    /// Curve parameter of every point: cumulative chord length from 0.
    pub params: Vec<f64>,
    pub start: End,
    pub end: End,
    /// Largest distance between the skeleton and the true curve, measured
    /// at the middle of every chord (the tolerance a polyline representation
    /// would need).
    pub deviation: f64,
}

/// Unit tangent of the intersection of `a` and `b` at a point on both
/// (`n_a × n_b`); `None` where the normals are parallel.
pub(crate) fn tangent_at(a: &Surface, b: &Surface, p: DVec3) -> Option<DVec3> {
    tangent_of(a.normal(a.project(p)), b.normal(b.project(p)))
}

/// The unit direction across both normals; `None` where they are parallel.
fn tangent_of(na: DVec3, nb: DVec3) -> Option<DVec3> {
    let t = na.cross(nb);
    let l = t.length();
    (l > 1e-12).then(|| t / l)
}

/// Sine of the angle between the normals of `a` and `b` at `p`.
pub(crate) fn normal_sine(a: &Surface, b: &Surface, p: DVec3) -> f64 {
    let na = a.normal(a.project(p));
    let nb = b.normal(b.project(p));
    na.cross(nb).length()
}

/// Branches that part from their crossing by less than this angle (radians)
/// run beside each other instead.
const CROSSING_ANGLE: f64 = 0.05;
/// Surfaces are tangent at a point of both where the sine between them is no
/// larger.
const TANGENT_SINE: f64 = 1e-6;

/// How nearly tangent two surfaces are along a piece of their intersection
/// curve ([`MarchedCurve::tangency`]); each minimum with the point where it
/// occurs.
#[derive(Clone, Copy, Debug)]
pub struct Tangency {
    /// The smallest sine of the angle between the surfaces: a surface moved
    /// by `δ` moves the curve by about `δ / sine`.
    pub sine: (f64, DVec3),
    /// The smallest estimated gap between the surfaces beside the curve
    /// (see [`sine_and_gap`]): below the tolerance the surfaces nearly touch
    /// there, and the topology is ill-determined.
    pub gap: (f64, DVec3),
}

/// Normal curvature of `s` at its point `p` in the tangent direction `w`,
/// signed against the normal `n` (`None` where the parametrisation is
/// singular, at a pole).
pub fn normal_curvature(s: &Surface, p: DVec3, n: DVec3, w: DVec3) -> Option<f64> {
    normal_curvature_at(s, s.project(p), n, w)
}

/// [`normal_curvature`] at the parameters `uv`.
fn normal_curvature_at(s: &Surface, uv: DVec2, n: DVec3, w: DVec3) -> Option<f64> {
    let [pu, pv] = s.d1(uv);
    let [puu, puv, pvv] = s.d2(uv);
    let (g00, g01, g11) = (pu.dot(pu), pu.dot(pv), pv.dot(pv));
    let det = g00 * g11 - g01 * g01;
    // At or next to a pole (a sphere's, a cone's apex, a degenerate edge
    // of a patch) one tangent shrinks to nothing and the forms lose every
    // digit: no curvature from them there (the caller bounds it instead).
    if det <= 1e-12 * g00 * g11 || det <= 0.0 || g00.min(g11) <= 1e-10 * g00.max(g11) {
        return None;
    }
    let (r0, r1) = (w.dot(pu), w.dot(pv));
    let (a, b) = ((g11 * r0 - g01 * r1) / det, (g00 * r1 - g01 * r0) / det);
    let first = a * a * g00 + 2.0 * a * b * g01 + b * b * g11;
    let second = a * a * puu.dot(n) + 2.0 * a * b * puv.dot(n) + b * b * pvv.dot(n);
    (first > 0.0).then(|| second / first)
}

/// At a point `p` of both surfaces: the sine of the angle between them and
/// the estimated gap between them beside the curve. Across the curve (along
/// `w = n_a × t` in the common tangent plane) the distance between the
/// surfaces is about `g(s) = sine·s + ½·k·s²`, `k` the difference of their
/// normal curvatures along `w`; it has an extremum `sine² / (2k)` at
/// `s = −sine / k`, where the surfaces come closest to touching (with a
/// second intersection branch just beyond when the model holds). Where that
/// gap is above the tolerance the curve is well-determined even at a small
/// sine; where it is not, a tolerance-sized change decides the topology.
pub fn sine_and_gap(a: &Surface, b: &Surface, p: DVec3) -> (f64, f64) {
    sine_and_gap_at(a, b, p, [a.project(p), b.project(p)])
}

/// [`sine_and_gap`] at a point whose parameters on both are known.
fn sine_and_gap_at(a: &Surface, b: &Surface, p: DVec3, [ua, ub]: [DVec2; 2]) -> (f64, f64) {
    let na = a.normal(ua);
    let nb = b.normal(ub);
    let cross = na.cross(nb);
    let sine = cross.length();
    if sine <= 1e-15 {
        return (sine, 0.0);
    }
    let w = na.cross(cross / sine);
    let k = match (
        normal_curvature_at(a, ua, na, w),
        normal_curvature_at(b, ub, na, w),
    ) {
        (Some(ka), Some(kb)) => (ka - kb).abs(),
        // A pole: bound the difference by the curvatures.
        _ => curvature_at(a, p) + curvature_at(b, p),
    };
    let gap = if k > 0.0 {
        sine * sine / (2.0 * k)
    } else {
        f64::INFINITY
    };
    (sine, gap)
}

/// The point on both surfaces near `x` (Newton on the two tangent planes).
/// With `along`, the point is also kept in the plane through `x`
/// perpendicular to `along` (a well-defined foot for evaluation and
/// marching). `None` when it does not converge to within `LINEAR / 100`.
pub fn refine_point(a: &Surface, b: &Surface, x: DVec3, along: Option<DVec3>) -> Option<DVec3> {
    if !x.is_finite() {
        return None;
    }
    // The feet of one step seed those of the next; where that search settles
    // in the wrong place, every foot is searched over the whole surface.
    refine([a, b], [None, None], true, x, along)
        .or_else(|| refine([a, b], [None, None], false, x, along))
        .map(|f| f.0)
}

/// [`refine_point`] from known parameters near the point on both surfaces:
/// it stays on that part of each surface (a coil that comes near itself has
/// others beside it). With the parameters of the point on both.
fn refine_near(
    a: &Surface,
    b: &Surface,
    near: [DVec2; 2],
    x: DVec3,
    along: DVec3,
) -> Option<(DVec3, [DVec2; 2])> {
    if !x.is_finite() {
        return None;
    }
    refine([a, b], near.map(Some), true, x, Some(along)).or_else(|| {
        let y = refine_point(a, b, x, Some(along))?;
        Some((y, [a.project(y), b.project(y)]))
    })
}

/// The closest points of one surface to a run of points.
struct Foot<'a> {
    s: &'a Surface,
    /// The last parameters, when the search continues from them.
    last: Option<DVec2>,
    keep: bool,
}

impl Foot<'_> {
    fn closest(&mut self, p: DVec3) -> (DVec2, DVec3) {
        let (Surface::Bspline(s), true) = (self.s, self.keep) else {
            return self.s.closest(p);
        };
        let uv = self
            .last
            .and_then(|uv| s.project_from(p, uv, f64::INFINITY))
            .unwrap_or_else(|| s.project(p));
        self.last = Some(uv);
        (uv, s.eval(uv))
    }
}

/// The iteration of [`refine_point`]; `near` and `keep`: see [`Foot`].
fn refine(
    [a, b]: [&Surface; 2],
    near: [Option<DVec2>; 2],
    keep: bool,
    x: DVec3,
    along: Option<DVec3>,
) -> Option<(DVec3, [DVec2; 2])> {
    let [mut fa, mut fb] = [(a, near[0]), (b, near[1])].map(|(s, last)| Foot { s, last, keep });
    let mut y = x;
    let scale = 1.0 + x.length();
    let stop = 1e-13 * scale;
    for _ in 0..64 {
        let (ua, pa) = fa.closest(y);
        let (ub, pb) = fb.closest(y);
        let (na, nb) = (a.normal(ua), b.normal(ub));
        let (ra, rb) = (na.dot(pa - y), nb.dot(pb - y));
        if ra.abs() <= stop && rb.abs() <= stop {
            break;
        }
        let mut delta = DVec3::ZERO;
        let mut solved = false;
        if let Some(t) = along {
            let rt = t.dot(x - y);
            let det = na.dot(nb.cross(t));
            if det.abs() > 1e-10 {
                // Cramer's rule for [na; nb; t]·δ = [ra; rb; rt].
                delta = (nb.cross(t) * ra + t.cross(na) * rb + na.cross(nb) * rt) / det;
                solved = true;
            }
        }
        if !solved {
            // The shortest step onto both tangent planes, by the cross product:
            // 1 − (na·nb)² keeps no digits at small angles.
            let w = na.cross(nb);
            let det = w.length_squared();
            if det > 1e-10 {
                delta = (nb.cross(w) * ra + w.cross(na) * rb) / det;
            } else {
                // Normals parallel: alternate projections.
                delta = 0.5 * (pa + pb) - y;
            }
        }
        let lim = 10.0 * (pa.distance(y) + pb.distance(y)) + 1e-9 * scale;
        if delta.length() > lim {
            delta = delta.normalize_or_zero() * lim;
        }
        y += delta;
        if !y.is_finite() {
            return None;
        }
    }
    let ((ua, pa), (ub, pb)) = (fa.closest(y), fb.closest(y));
    let err = pa.distance(y).max(pb.distance(y));
    (err <= 0.01 * tol::LINEAR).then_some((y, [ua, ub]))
}

impl MarchedCurve {
    pub fn range(&self) -> [f64; 2] {
        [0.0, *self.params.last().unwrap_or(&0.0)]
    }

    pub fn is_closed(&self) -> bool {
        self.start == End::Closed
    }

    /// Segment index and fraction of `t` (clamped to the range; closed
    /// curves are periodic with their length).
    fn locate(&self, t: f64) -> (usize, f64) {
        let n = self.params.len();
        if n < 2 {
            return (0, 0.0);
        }
        let len = self.params[n - 1];
        let t = if self.is_closed() && len > 0.0 {
            t.rem_euclid(len)
        } else {
            t.clamp(0.0, len)
        };
        let i = self.params.partition_point(|&p| p <= t).clamp(1, n - 1) - 1;
        let len = self.params[i + 1] - self.params[i];
        let f = if len > 0.0 {
            (t - self.params[i]) / len
        } else {
            0.0
        };
        (i, f)
    }

    /// The parameters on both surfaces about the fraction `f` of segment `i`.
    fn near(&self, i: usize, f: f64) -> [DVec2; 2] {
        [&self.uv_a, &self.uv_b].map(|uv| uv[i].lerp(uv[i + 1], f))
    }

    /// The point of the curve at `t`: on both surfaces (refined).
    pub fn eval(&self, t: f64) -> DVec3 {
        let (i, f) = self.locate(t);
        if self.points.len() < 2 {
            return self.points.first().copied().unwrap_or(DVec3::ZERO);
        }
        if f <= 0.0 {
            return self.points[i];
        }
        if f >= 1.0 {
            return self.points[i + 1];
        }
        let (p, q) = (self.points[i], self.points[i + 1]);
        let x = p.lerp(q, f);
        let chord = (q - p).normalize_or_zero();
        refine_near(&self.a, &self.b, self.near(i, f), x, chord).map_or(x, |f| f.0)
    }

    /// The parameters of skeleton point `i` on both surfaces.
    fn skeleton_uv(&self, i: usize) -> [DVec2; 2] {
        [(&self.a, &self.uv_a), (&self.b, &self.uv_b)].map(|(s, uv)| match s {
            // Searched for once, when the curve was made.
            Surface::Bspline(_) => uv[i],
            _ => s.project(self.points[i]),
        })
    }

    /// The point at `t` ([`MarchedCurve::eval`]) with its parameters on both
    /// surfaces.
    fn eval_uv(&self, t: f64) -> (DVec3, [DVec2; 2]) {
        if self.points.len() < 2 {
            let p = self.eval(t);
            return (p, [self.a.project(p), self.b.project(p)]);
        }
        let (i, f) = self.locate(t);
        if f <= 0.0 || f >= 1.0 {
            let i = if f <= 0.0 { i } else { i + 1 };
            return (self.points[i], self.skeleton_uv(i));
        }
        let (p, q) = (self.points[i], self.points[i + 1]);
        let x = p.lerp(q, f);
        let chord = (q - p).normalize_or_zero();
        refine_near(&self.a, &self.b, self.near(i, f), x, chord)
            .unwrap_or_else(|| (x, [self.a.project(x), self.b.project(x)]))
    }

    /// Unit tangent at `t`, in the direction of increasing `t`.
    pub fn tangent(&self, t: f64) -> DVec3 {
        self.eval_tangent(t).1
    }

    /// The point and the unit tangent at `t`.
    fn eval_tangent(&self, t: f64) -> (DVec3, DVec3) {
        let (i, _) = self.locate(t);
        let chord = self
            .points
            .get(i + 1)
            .map(|q| (*q - self.points[i]).normalize_or_zero())
            .unwrap_or(DVec3::ZERO);
        let (p, [ua, ub]) = self.eval_uv(t);
        let d = match tangent_of(self.a.normal(ua), self.b.normal(ub)) {
            Some(d) if d.dot(chord) < 0.0 => -d,
            Some(d) => d,
            None => chord,
        };
        (p, d)
    }

    /// The point at `t` ([`MarchedCurve::eval`]) and the derivative of that
    /// parametrisation. `eval` puts the point of the true curve in the plane
    /// through the chord point `x(t)` normal to the chord `c`, so the point
    /// moves along the curve's tangent `T = n_a × n_b` with `c·dy/dt =
    /// c·dx/dt`: `dy/dt = T (c·dx/dt) / (T·c)`, exact where `eval` is (one
    /// refinement instead of the two more a difference quotient needs, and no
    /// cancellation). Where the point could not be refined, or the tangent
    /// runs across the chord, the chord's derivative.
    pub fn eval_d1(&self, t: f64) -> (DVec3, DVec3) {
        if self.points.len() < 2 {
            return (self.eval(t), DVec3::ZERO);
        }
        let (i, f) = self.locate(t);
        let (p, q) = (self.points[i], self.points[i + 1]);
        let len = self.params[i + 1] - self.params[i];
        let dx = if len > 0.0 {
            (q - p) / len
        } else {
            DVec3::ZERO
        };
        let c = (q - p).normalize_or_zero();
        let found = if f <= 0.0 || f >= 1.0 {
            Some(self.eval_uv(t))
        } else {
            refine_near(&self.a, &self.b, self.near(i, f), p.lerp(q, f), c)
        };
        let Some((y, [ua, ub])) = found else {
            return (p.lerp(q, f), dx);
        };
        let d = match tangent_of(self.a.normal(ua), self.b.normal(ub)) {
            Some(tn) if tn.dot(c).abs() > 1e-6 => tn * (c.dot(dx) / tn.dot(c)),
            _ => dx,
        };
        (y, d)
    }

    /// Parameters on `a` and `b` of the point at `t`, continuous with the
    /// stored (unwrapped) parameters.
    pub fn uv(&self, t: f64) -> (DVec2, DVec2) {
        let p = self.eval(t);
        let (i, f) = self.locate(t);
        let j = (i + 1).min(self.points.len() - 1);
        let near_a = self.uv_a[i].lerp(self.uv_a[j], f);
        let near_b = self.uv_b[i].lerp(self.uv_b[j], f);
        (
            unwrap_near(&self.a, self.a.project(p), near_a),
            unwrap_near(&self.b, self.b.project(p), near_b),
        )
    }

    /// Parameter of the point of the curve closest to `p` (closed curves:
    /// in `[0, L)`).
    pub fn project(&self, p: DVec3) -> f64 {
        let [lo, hi] = self.range();
        let t = self.project_in(p, lo, hi);
        if self.is_closed() && hi > 0.0 {
            let w = t.rem_euclid(hi);
            if w >= hi {
                0.0
            } else {
                w
            }
        } else {
            t
        }
    }

    /// Parameter in `[t0, t1]` of the point of the curve closest to `p`
    /// within that range (closed curves: the range may run past `L`).
    pub fn project_in(&self, p: DVec3, t0: f64, t1: f64) -> f64 {
        let n = self.points.len();
        if n < 2 || t1 <= t0 {
            return t0;
        }
        let len = self.range()[1];
        let ks: Vec<f64> = if self.is_closed() && len > 0.0 {
            let k0 = (t0 / len).floor() as i64;
            let k1 = ((t1 / len).floor() as i64).min(k0 + 2);
            (k0..=k1).map(|k| k as f64 * len).collect()
        } else {
            vec![0.0]
        };
        // The closest point of the skeleton within the range ...
        let mut best = (f64::INFINITY, t0);
        for off in ks {
            for i in 0..n - 1 {
                let (pa, pb) = (self.params[i] + off, self.params[i + 1] + off);
                if pb < t0 || pa > t1 || pb <= pa {
                    continue;
                }
                let (a, b) = (self.points[i], self.points[i + 1]);
                let d = b - a;
                let l2 = d.length_squared();
                let s_lo = ((t0 - pa) / (pb - pa)).max(0.0);
                let s_hi = ((t1 - pa) / (pb - pa)).min(1.0);
                let s = if l2 > 0.0 {
                    ((p - a).dot(d) / l2).clamp(s_lo, s_hi)
                } else {
                    s_lo
                };
                let dist = (a + d * s).distance(p);
                if dist < best.0 {
                    best = (dist, pa + s * (pb - pa));
                }
            }
        }
        // ... then the root of g(t) = (p − P(t))·T(t). The parameter is close
        // to arc length, so g falls by about 1 per unit near the curve, but by
        // more the farther `p` is on the outer side of a bend: the fall is
        // measured from step to step, and a step that ends farther from `p`
        // is taken again, shorter.
        let mut t = best.1;
        let (q, tan) = self.eval_tangent(t);
        let (mut g, mut dist, mut fall) = ((p - q).dot(tan), p.distance(q), 1.0_f64);
        for _ in 0..24 {
            let next = (t + g / fall).clamp(t0, t1);
            if (next - t).abs() < 1e-12 {
                break;
            }
            let (q, tan) = self.eval_tangent(next);
            let (g1, d1) = ((p - q).dot(tan), p.distance(q));
            let measured = (g - g1) / (next - t);
            if d1 > dist + 1e-12 * (1.0 + dist) {
                fall = measured.max(2.0 * fall);
                continue;
            }
            if (next - t).abs() > 1e-9 {
                fall = measured.max(0.1);
            }
            (t, g, dist) = (next, g1, d1);
        }
        t
    }

    /// The ends at which its branches cross: the surfaces are tangent there
    /// (and not only near to it, as at a neck a few tolerances wide).
    fn crossings(&self) -> Vec<DVec3> {
        let crossing = |end: &End| match end {
            End::Point(p) => (normal_sine(&self.a, &self.b, *p) <= TANGENT_SINE).then_some(*p),
            _ => None,
        };
        [self.start, self.end].iter().filter_map(crossing).collect()
    }

    /// How nearly tangent the two surfaces are along `[t0, t1]`, over the
    /// skeleton points in the range and its ends (booleans.md §14). Where the
    /// curve runs into a crossing of its branches counts as plain.
    pub fn tangency(&self, t0: f64, t1: f64) -> Tangency {
        let len = self.range()[1];
        let offs: Vec<f64> = if self.is_closed() && len > 0.0 {
            let k0 = (t0 / len).floor() as i64;
            (k0..=k0 + 2).map(|k| k as f64 * len).collect()
        } else {
            vec![0.0]
        };
        let start = self.eval_uv(t0);
        let mut out = Tangency {
            sine: (f64::INFINITY, start.0),
            gap: (f64::INFINITY, start.0),
        };
        let ends = [start, self.eval_uv(t1)];
        let crossings = self.crossings();
        // Whether the small angle or gap at `q` is only that of two branches
        // running into the point where they cross: they part from it at a
        // plain angle, the other one `2·sine / k` away (`gap = sine² / 2k`).
        let nears_crossing = |q: DVec3, sine: f64, gap: f64| {
            crossings.iter().any(|c| {
                let d = q.distance(*c);
                d <= tol::LINEAR || 4.0 * gap >= CROSSING_ANGLE * d * sine
            })
        };
        let inner = offs.iter().flat_map(|off| {
            (0..self.points.len())
                .filter(move |&i| self.params[i] + off >= t0 && self.params[i] + off <= t1)
                .map(|i| (self.points[i], self.skeleton_uv(i)))
        });
        for (q, uv) in ends.into_iter().chain(inner) {
            let (s, g) = sine_and_gap_at(&self.a, &self.b, q, uv);
            if nears_crossing(q, s, g) {
                continue;
            }
            if s < out.sine.0 {
                out.sine = (s, q);
            }
            if g < out.gap.0 {
                out.gap = (g, q);
            }
        }
        out
    }

    /// Whether the definition is usable: a skeleton of finite points with
    /// increasing parameters on valid surfaces, closed when it says so.
    pub fn validate(&self) -> Result<(), &'static str> {
        let n = self.points.len();
        if n < 2 || self.params.len() != n || self.uv_a.len() != n || self.uv_b.len() != n {
            return Err("intersection curve skeleton is incomplete");
        }
        if self.points.iter().any(|p| !p.is_finite()) || self.params.iter().any(|t| !t.is_finite())
        {
            return Err("intersection curve is not finite");
        }
        if self.params[0] != 0.0 || self.params.windows(2).any(|w| w[1] < w[0]) {
            return Err("intersection curve parameters do not increase");
        }
        if self.params[n - 1] <= tol::LINEAR {
            return Err("intersection curve is not longer than the tolerance");
        }
        self.a.validate()?;
        self.b.validate()?;
        if self.is_closed() && self.points[0].distance(self.points[n - 1]) > tol::LINEAR {
            return Err("closed intersection curve does not close");
        }
        Ok(())
    }

    /// Parameters strictly inside `(t0, t1)` at which to sample the curve
    /// for display and charts: every skeleton point, and between them enough
    /// points that each piece turns by at most one segment angle (`2π /
    /// segments`, as for circles) and is at most that angle times half the
    /// curve's size long (so the chord error of the samples is bounded like
    /// that of a circle of that radius).
    pub fn sample_params(&self, t0: f64, t1: f64, segments: usize) -> Vec<f64> {
        let step = std::f64::consts::TAU / segments.max(3) as f64;
        let (lo, hi) = self.points.iter().fold(
            (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)),
            |(lo, hi), &p| (lo.min(p), hi.max(p)),
        );
        let chord_max = (0.5 * (hi - lo).length() * step).max(10.0 * tol::LINEAR);
        let len = self.range()[1];
        // Skeleton points closer to an end than this are left out (a range
        // ending a rounding error past a skeleton point, or a vertex just
        // beside one, must not give a second, almost coincident sample).
        let eps = (10.0 * tol::LINEAR).min(0.25 * (t1 - t0));
        let offs: Vec<f64> = if self.is_closed() && len > 0.0 {
            let k0 = (t0 / len).floor() as i64;
            (k0..=k0 + 2).map(|k| k as f64 * len).collect()
        } else {
            vec![0.0]
        };
        let mut inner: Vec<f64> = offs
            .iter()
            .flat_map(|off| self.params.iter().map(move |&p| p + off))
            .filter(|&p| p > t0 + eps && p < t1 - eps)
            .collect();
        inner.sort_by(f64::total_cmp);
        inner.dedup_by(|a, b| (*a - *b).abs() <= eps);
        let mut knots = vec![t0];
        knots.extend(inner);
        knots.push(t1);
        let mut out = Vec::new();
        let mut from = self.eval_tangent(t0);
        for w in knots.windows(2) {
            let (a, b) = (w[0], w[1]);
            let to = self.eval_tangent(b);
            let turn = from.1.angle_between(to.1);
            let chord = from.0.distance(to.0);
            from = to;
            let pieces = ((turn / step).ceil().max((chord / chord_max).ceil()) as usize).max(1);
            for i in 1..pieces {
                out.push(a + (b - a) * i as f64 / pieces as f64);
            }
            if b < t1 {
                out.push(b);
            }
        }
        out
    }

    /// The same curve run backwards.
    pub fn reversed(&self) -> MarchedCurve {
        let total = self.range()[1];
        let mut m = self.clone();
        m.points.reverse();
        m.uv_a.reverse();
        m.uv_b.reverse();
        m.params = self.params.iter().rev().map(|p| total - p).collect();
        m.start = self.end;
        m.end = self.start;
        m
    }

    /// The same curve with the roles of the surfaces exchanged.
    pub fn swapped(&self) -> MarchedCurve {
        let mut m = self.clone();
        std::mem::swap(&mut m.a, &mut m.b);
        std::mem::swap(&mut m.uv_a, &mut m.uv_b);
        m
    }

    /// Distance from `p` to the skeleton.
    pub(crate) fn skeleton_distance(&self, p: DVec3) -> f64 {
        let mut best = f64::INFINITY;
        for w in self.points.windows(2) {
            best = best.min(segment_distance(p, w[0], w[1]));
        }
        if self.points.len() == 1 {
            best = self.points[0].distance(p);
        }
        best
    }

    /// Build from traced points: parameters, unwrapped uv, deviation.
    pub fn from_points(
        a: &Surface,
        b: &Surface,
        points: Vec<DVec3>,
        start: End,
        end: End,
    ) -> MarchedCurve {
        let mut params = Vec::with_capacity(points.len());
        let mut acc = 0.0;
        for (i, p) in points.iter().enumerate() {
            if i > 0 {
                acc += p.distance(points[i - 1]);
            }
            params.push(acc);
        }
        let uv_a = unwrap_along(a, &points);
        let uv_b = unwrap_along(b, &points);
        let mut m = MarchedCurve {
            a: a.clone(),
            b: b.clone(),
            points,
            uv_a,
            uv_b,
            params,
            start,
            end,
            deviation: 0.0,
        };
        let mut dev: f64 = 0.0;
        for i in 0..m.points.len().saturating_sub(1) {
            let mid = 0.5 * (m.params[i] + m.params[i + 1]);
            let chord_mid = 0.5 * (m.points[i] + m.points[i + 1]);
            dev = dev.max(m.eval(mid).distance(chord_mid));
        }
        m.deviation = dev;
        m
    }
}

pub(crate) fn segment_distance(p: DVec3, a: DVec3, b: DVec3) -> f64 {
    let d = b - a;
    let l2 = d.length_squared();
    let s = if l2 > 0.0 {
        ((p - a).dot(d) / l2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (a + d * s).distance(p)
}

/// `uv` with periodic parameters moved by whole periods next to `near`.
fn unwrap_near(s: &Surface, uv: DVec2, near: DVec2) -> DVec2 {
    let d = s.domain();
    let mut out = uv;
    if let Some(p) = d.u_period {
        out.x = uv.x + p * ((near.x - uv.x) / p).round();
    }
    if let Some(p) = d.v_period {
        out.y = uv.y + p * ((near.y - uv.y) / p).round();
    }
    out
}

/// Parameters of the points on `s`, unwrapped along the polyline. At a pole
/// `u` is undefined: it is taken from the previous (or next) point.
fn unwrap_along(s: &Surface, points: &[DVec3]) -> Vec<DVec2> {
    let mut out: Vec<DVec2> = Vec::with_capacity(points.len());
    let at_pole: Vec<bool> = points
        .iter()
        .map(|p| s.pole_at(*p, tol::LINEAR).is_some())
        .collect();
    for (i, p) in points.iter().enumerate() {
        let uv = s.project(*p);
        let uv = match out.last() {
            Some(&prev) => unwrap_near(s, uv, prev),
            None => uv,
        };
        out.push(uv);
        if at_pole[i] && i > 0 {
            out[i].x = out[i - 1].x;
        }
    }
    // A pole at the start takes u from the next point.
    if out.len() > 1 && at_pole[0] {
        out[0].x = out[1].x;
    }
    out
}

/// A bound on the curvature of the surface near its point `p`.
fn curvature_at(s: &Surface, p: DVec3) -> f64 {
    match s {
        Surface::Plane(_) => 0.0,
        Surface::Cylinder(c) => 1.0 / c.radius,
        Surface::Sphere(c) => 1.0 / c.radius,
        Surface::Torus(t) => 1.0 / t.minor.min(t.major - t.minor),
        Surface::Cone(c) => {
            let l = c.frame.to_local(p);
            let rho = l.x.hypot(l.y).max(1e-3 * tol::LINEAR.sqrt());
            1.0 / (rho * c.half_angle.cos())
        }
        Surface::Extrusion(x) => 1.0 / x.min_radius(),
        Surface::Sweep(x) => 1.0 / x.min_radius(),
        Surface::Bspline(x) => 1.0 / x.min_radius(),
    }
}

/// The curvature of the surface at its point `p`: the larger principal
/// curvature there for the free-form surfaces (whose [`curvature_at`] is
/// the bound over the whole surface), [`curvature_at`] for the others.
/// A thin elliptic extrusion or sweep bends sharply only along its narrow
/// ends; marching its whole intersection at the step of those ends made
/// thousands of points (intersections.md, "step length").
fn local_curvature(s: &Surface, p: DVec3) -> f64 {
    match s {
        Surface::Extrusion(_) | Surface::Sweep(_) | Surface::Bspline(_) => {
            let uv = s.project(p);
            let [su, sv] = s.d1(uv);
            let [suu, suv, svv] = s.d2(uv);
            let n = s.normal(uv);
            let (e, f, g) = (su.dot(su), su.dot(sv), sv.dot(sv));
            let (l, m, nn) = (suu.dot(n), suv.dot(n), svv.dot(n));
            let det = e * g - f * f;
            if !(det > 1e-24) {
                return curvature_at(s, p);
            }
            let gauss = (l * nn - m * m) / det;
            let mean = (e * nn - 2.0 * f * m + g * l) / (2.0 * det);
            let k = mean.abs() + (mean * mean - gauss).max(0.0).sqrt();
            if k.is_finite() {
                // Never sharper than the surface's own bound.
                k.min(curvature_at(s, p))
            } else {
                curvature_at(s, p)
            }
        }
        _ => curvature_at(s, p),
    }
}

fn free_form(s: &Surface) -> bool {
    matches!(
        s,
        Surface::Extrusion(_) | Surface::Sweep(_) | Surface::Bspline(_)
    )
}

/// Whether a branch may run through `p` on `s`: on a B-spline surface,
/// within its domain grown by half its extension (so a branch crosses the
/// patch's edge and ends just past it); elsewhere always.
pub(crate) fn on_patch(s: &Surface, p: DVec3) -> bool {
    match s {
        Surface::Bspline(b) => b.within(b.project(p), 0.5),
        _ => true,
    }
}

/// Whether `p` projects to the limit of a B-spline surface: past its edge.
fn past_patch(s: &Surface, p: DVec3) -> bool {
    match s {
        Surface::Bspline(b) => b.at_limit(b.project(p)),
        _ => false,
    }
}

/// Where the intersection of `s` and `o` near `x` crosses the edge of the
/// B-spline surface `s` ahead (direction `tan`, within `reach`): the point
/// of the boundary iso-curve of `s` on `o`, solved by Newton steps along
/// the iso-curve. `None` when `s` is not a B-spline surface at its limit
/// there, or no such point is found within reach.
fn edge_point(s: &Surface, o: &Surface, x: DVec3, tan: DVec3, reach: f64) -> Option<DVec3> {
    let Surface::Bspline(b) = s else {
        return None;
    };
    let ahead = b.project(x + tan * (0.5 * reach));
    if !b.at_limit(ahead) {
        return None;
    }
    let d = b.domain();
    let uv = b.project(x);
    // The direction at its limit ahead, and the limit's value.
    let mut fixed = None;
    for k in 0..2 {
        if b.periodic()[k] {
            continue;
        }
        let e = b.extension(k);
        let tol = tol::PARAM * (d[k][1] - d[k][0]);
        if ahead[k] <= d[k][0] - e + tol {
            fixed = Some((k, d[k][0] - e));
            break;
        }
        if ahead[k] >= d[k][1] + e - tol {
            fixed = Some((k, d[k][1] + e));
            break;
        }
    }
    let (k, t) = fixed?;
    let free = 1 - k;
    let at = |w: f64| {
        let mut q = uv;
        q[k] = t;
        q[free] = w;
        s.eval(q)
    };
    let g = |w: f64| signed_distance(o, at(w));
    let width = d[free][1] - d[free][0];
    let h = 1e-7 * width;
    let mut w = uv[free];
    for _ in 0..30 {
        let f = g(w);
        if f.abs() <= 1e-3 * tol::LINEAR {
            let p = at(w);
            let ok = p.distance(x) <= reach && (p - x).dot(tan) >= -tol::LINEAR;
            return ok.then_some(p);
        }
        let df = (g(w + h) - g(w - h)) / (2.0 * h);
        if !df.is_finite() || df.abs() < 1e-14 {
            return None;
        }
        w -= f / df;
        if !w.is_finite() {
            return None;
        }
    }
    None
}

/// Ends a branch at the edge point `e`: a new last point, or in place of
/// the last one when within the modelling tolerance of it (the seed too:
/// a seed that close to the edge is moved onto it).
fn land(pts: &mut Vec<DVec3>, e: DVec3) {
    let last = pts.len() - 1;
    if e.distance(pts[last]) > tol::LINEAR {
        pts.push(e);
    } else {
        pts[last] = e;
    }
}

/// Marching parameters.
pub(crate) struct Tracer {
    pub a: Surface,
    pub b: Surface,
    pub region: Aabb,
    /// Known junction points; a branch reaching one ends there. Tangent
    /// points found while tracing are added.
    pub junctions: std::cell::RefCell<Vec<DVec3>>,
    /// Radius around a junction where a branch snaps onto it.
    pub snap: f64,
    /// The longest step anywhere: a twentieth of the smallest radius of
    /// curvature of either surface, at most a sixteenth of the region.
    pub h_max: f64,
    /// The longest step where both surfaces bend gently: at most a
    /// sixteenth of the region. Each step may grow up to a twentieth of the
    /// local radius of curvature, between `h_max` and this.
    pub h_max_far: f64,
    pub h_min: f64,
}

/// Largest turn of the tangent over one step (radians).
const MAX_TURN: f64 = 0.1;
/// Most points of one branch.
const MAX_POINTS: usize = 200_000;

impl Tracer {
    /// The tangent at `p` oriented like `prev`, and whether that needed a
    /// flip of `n_a × n_b`.
    fn tangent(&self, p: DVec3, prev: DVec3) -> Option<(DVec3, bool)> {
        let t = tangent_at(&self.a, &self.b, p)?;
        Some(if t.dot(prev) < 0.0 {
            (-t, true)
        } else {
            (t, false)
        })
    }

    /// The tangent point of the surfaces on the traced piece `x → y` (where
    /// `n_a × n_b` reversed): the place of the smallest normal angle.
    fn locate_tangency(&self, x: DVec3, y: DVec3, tan: DVec3) -> DVec3 {
        let at = |s: f64| {
            let g = x.lerp(y, s);
            refine_point(&self.a, &self.b, g, Some(tan))
                .or_else(|| refine_point(&self.a, &self.b, g, None))
        };
        let cost = |s: f64| at(s).map_or(f64::INFINITY, |p| normal_sine(&self.a, &self.b, p));
        let (s, c) = super::poly::golden_min(cost, 0.0, 1.0, 60);
        match at(s) {
            Some(p) if c.is_finite() => p,
            // Both ends are on the two surfaces.
            _ if normal_sine(&self.a, &self.b, x) <= normal_sine(&self.a, &self.b, y) => x,
            _ => y,
        }
    }

    /// How far ahead of the end of `pts` to look for a tangent point: twice as
    /// far as the angle between the normals, which fell over the last steps,
    /// needs to fall to nothing. The steps stop where that angle is small
    /// against the curvature, so surfaces that part slowly along the curve
    /// leave many smallest steps to go.
    fn tangency_reach(&self, pts: &[DVec3]) -> f64 {
        let least = 8.0 * self.h_min;
        // Over some steps: the last ones are hardly longer than the error of
        // their points.
        let back = pts.len().saturating_sub(9);
        let (Some(from), Some(x)) = (pts.get(back), pts.last()) else {
            return least;
        };
        let sine = |p: DVec3| normal_sine(&self.a, &self.b, p);
        let (before, now) = (sine(*from), sine(*x));
        if before <= now {
            return least;
        }
        let left = now * from.distance(*x) / (before - now);
        (2.0 * left).clamp(least, 1e3 * self.h_min)
    }

    /// Trace from `seed` (on both surfaces) in direction `dir` (± the
    /// tangent) until the curve closes, leaves the region or reaches a
    /// junction.
    pub fn trace(&self, seed: DVec3, dir: DVec3) -> Result<(Vec<DVec3>, End), IsectError> {
        let mut pts = vec![seed];
        let mut tan = dir;
        // Whether the travel direction is −(n_a × n_b); it can only change at
        // a tangent point of the surfaces.
        let flipped = tangent_at(&self.a, &self.b, seed).is_some_and(|t| t.dot(dir) < 0.0);
        let mut h = 0.25 * self.h_max;
        let mut travelled = 0.0;
        let mut tiny = 0usize;
        let margin = 1e-3 * self.region.diagonal().max(1.0);
        loop {
            if crate::interrupt::poll() {
                return Err(IsectError::Stopped);
            }
            if pts.len() > MAX_POINTS {
                return Err(IsectError::Uncertain {
                    reason: "intersection curve too long to trace",
                    near: seed,
                });
            }
            let x = *pts.last().unwrap();
            // A junction ahead within reach ends the branch.
            let known = self.junctions.borrow().clone();
            if let Some(&j) = known.iter().find(|&&j| {
                let d = j - x;
                d.length() <= self.snap.max(1.5 * h)
                    && (d.length() <= 1e3 * tol::LINEAR || d.normalize().dot(tan) > 0.5)
                    && (pts.len() > 1 || d.length() <= 1e3 * tol::LINEAR)
            }) {
                if j.distance(x) > 0.0 {
                    pts.push(j);
                }
                return Ok((pts, End::Point(j)));
            }
            // A tangency of the surfaces (where branches meet) is at least
            // φ / κ away when the normals differ by φ and turn at most at the
            // rate κ: never step over such a place coarsely (branch jumping
            // at near-singular necks).
            let (ka, kb) = (local_curvature(&self.a, x), local_curvature(&self.b, x));
            let kappa = ka + kb;
            // The longest step: a twentieth of the smaller radius of
            // curvature where the curve is now (see `Tracer::h_max`).
            let h_cap = if free_form(&self.a) || free_form(&self.b) {
                self.h_max.max(
                    (0.05 / ka.max(kb).max(1e-300))
                        .min(self.h_max_far)
                        .max(1e3 * tol::LINEAR),
                )
            } else {
                self.h_max
            };
            h = h.min(h_cap);
            if kappa > 0.0 {
                let phi = normal_sine(&self.a, &self.b, x).min(1.0).asin();
                h = h.min((0.25 * phi / kappa).max(0.5 * self.h_min));
            }
            // Surfaces nearly tangent all along the curve: tiny steps for a
            // long way. Give up explicitly rather than crawl.
            tiny = if h < 100.0 * self.h_min { tiny + 1 } else { 0 };
            if tiny > 2000 {
                return Err(IsectError::Uncertain {
                    reason: "surfaces nearly tangent along the intersection curve",
                    near: x,
                });
            }
            let (y, ty, flip) = loop {
                if h < self.h_min {
                    // At the edge of a B-spline surface (without room past
                    // it): the branch ends there.
                    let ahead = x + tan * (8.0 * self.h_min);
                    if past_patch(&self.a, ahead) || past_patch(&self.b, ahead) {
                        // End exactly on the edge, not up to a few
                        // smallest steps short of it.
                        let reach = 16.0 * self.h_min;
                        let edge = edge_point(&self.a, &self.b, x, tan, reach)
                            .or_else(|| edge_point(&self.b, &self.a, x, tan, reach));
                        if let Some(e) = edge {
                            land(&mut pts, e);
                        }
                        return Ok((pts, End::Region));
                    }
                    // Stuck in front of a tangent point that is not known:
                    // look for it just ahead.
                    let ahead = |s: f64| {
                        let g = x + tan * s;
                        refine_point(&self.a, &self.b, g, Some(tan))
                    };
                    let reach = self.tangency_reach(&pts);
                    let cost = |s: f64| {
                        ahead(s).map_or(f64::INFINITY, |p| normal_sine(&self.a, &self.b, p))
                    };
                    let (s, c) = super::poly::golden_min(cost, 0.0, reach, 60);
                    if c <= TANGENT_SINE {
                        if let Some(j) = ahead(s) {
                            self.junctions.borrow_mut().push(j);
                            pts.push(j);
                            return Ok((pts, End::Point(j)));
                        }
                    }
                    return Err(IsectError::Uncertain {
                        reason: "marching could not pass a near-tangent place",
                        near: x,
                    });
                }
                let guess = x + tan * h;
                let Some(y) = refine_point(&self.a, &self.b, guess, Some(tan)) else {
                    h *= 0.5;
                    continue;
                };
                let step = y - x;
                let len = step.length();
                let Some((ty, flip)) = self.tangent(y, tan) else {
                    h *= 0.5;
                    continue;
                };
                let cos = MAX_TURN.cos();
                if len < 0.3 * h || len > 2.0 * h || ty.dot(tan) < cos || step.dot(tan) < cos * len
                {
                    h *= 0.5;
                    continue;
                }
                // Branch jumping: the middle of the chord must refine onto the
                // curve within the sagitta the turn of the tangent allows
                // (a jump to a parallel neighbouring branch has almost no
                // turn but a large gap).
                let m0 = 0.5 * (x + y);
                let turn = ty.dot(tan).clamp(-1.0, 1.0).acos();
                let Some(m) = refine_point(&self.a, &self.b, m0, Some(step / len)) else {
                    h *= 0.5;
                    continue;
                };
                if m.distance(m0) > len * (0.25 * turn + 1e-3) + 10.0 * tol::LINEAR {
                    h *= 0.5;
                    continue;
                }
                if flip != flipped
                    && normal_sine(&self.a, &self.b, self.locate_tangency(x, y, tan)) > 0.05
                {
                    // A flip of n_a × n_b away from any tangency: a jump.
                    h *= 0.5;
                    continue;
                }
                break (y, ty, flip);
            };
            if let Some(&j) = known
                .iter()
                .find(|&&j| segment_distance(j, x, y) <= self.snap)
            {
                pts.push(j);
                return Ok((pts, End::Point(j)));
            }
            if flip != flipped {
                // Passed through a tangent point that is not a known junction:
                // end the branch there.
                let j = self.locate_tangency(x, y, tan);
                self.junctions.borrow_mut().push(j);
                pts.push(j);
                return Ok((pts, End::Point(j)));
            }
            // Closing the loop: the step passes the seed.
            if pts.len() >= 4 && travelled > 2.0 * h {
                let d = segment_distance(seed, x, y);
                if d <= (0.25 * h).max(10.0 * tol::LINEAR) && (seed - x).dot(tan) > 0.0 {
                    pts.push(seed);
                    return Ok((pts, End::Closed));
                }
            }
            let inside = |p: DVec3| {
                self.region.contains(p, margin) && on_patch(&self.a, p) && on_patch(&self.b, p)
            };
            if !inside(y) {
                // Cut at the box (or past the edge of a B-spline patch):
                // bisect on the chord, refining each point.
                let (mut lo, mut hi) = (0.0, 1.0);
                for _ in 0..40 {
                    let m = 0.5 * (lo + hi);
                    if inside(x.lerp(y, m)) {
                        lo = m;
                    } else {
                        hi = m;
                    }
                }
                // Past the edge of a B-spline surface without room beyond
                // it: end exactly on that edge.
                let reach = 2.0 * x.distance(y);
                if let Some(e) = edge_point(&self.a, &self.b, x, tan, reach)
                    .or_else(|| edge_point(&self.b, &self.a, x, tan, reach))
                {
                    land(&mut pts, e);
                    return Ok((pts, End::Region));
                }
                let cut = x.lerp(y, hi);
                let cut = refine_point(&self.a, &self.b, cut, Some(tan)).unwrap_or(y);
                if cut.distance(x) > tol::LINEAR {
                    pts.push(cut);
                }
                return Ok((pts, End::Region));
            }
            travelled += y.distance(x);
            pts.push(y);
            tan = ty;
            h = (h * 1.5).min(h_cap);
        }
    }
}
