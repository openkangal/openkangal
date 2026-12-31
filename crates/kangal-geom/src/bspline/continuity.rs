// SPDX-License-Identifier: AGPL-3.0-or-later
//! How two curves continue each other at their ends, and two faces along an
//! edge (docs/design/freeform-core.md §2): the gap, the angle, the jump of the
//! curvature and that of its rate.

use super::refine::find_span;
use super::shape::{
    basis_ders_n, curve_derivatives, polygon_length, uniform, Continuity, CurveEnd, Deviation,
    EdgeUv, ShapeError, CURVATURE_FLOOR, RATE_FLOOR,
};
use super::{BsplineCurve, BsplineSurface};
use glam::{DVec2, DVec3};

/// The angle between two directions in `[0, π]` (0 for a zero vector).
fn angle(a: DVec3, b: DVec3) -> f64 {
    let c = a.cross(b).length();
    let d = a.dot(b);
    if c == 0.0 && d == 0.0 {
        0.0
    } else {
        c.atan2(d)
    }
}

fn relative(k1: f64, k2: f64) -> f64 {
    (k1 - k2).abs() / k1.abs().max(k2.abs()).max(CURVATURE_FLOOR)
}

/// The curvature vector `(C' × C'') × C' / |C'|⁴` (zero where `C'` is).
pub(super) fn curvature_vector(d1: DVec3, d2: DVec3) -> DVec3 {
    let l2 = d1.dot(d1);
    if !(l2 > 0.0) {
        return DVec3::ZERO;
    }
    d1.cross(d2).cross(d1) / (l2 * l2)
}

/// How the curvature vector `k` changes with the length along a curve with the
/// derivatives `d1` to `d3`, square to the curve (along it the change is
/// `-|k|²` for every curve). It turns over with the way the curve is run.
fn curvature_change(d1: DVec3, d2: DVec3, d3: DVec3, k: DVec3) -> DVec3 {
    let speed = d1.length();
    let u = d1 / speed;
    // Of d3, what is no change of the bend: 3 v v' k, v the speed.
    (d3 - u * d3.dot(u) - k * (3.0 * speed * d2.dot(u))) / speed.powi(3)
}

/// What a difference of two rates is measured by.
fn rate_measure(rates: [f64; 2], bends: [f64; 2]) -> f64 {
    let squares = bends.map(|k| k * k);
    (rates.into_iter().chain(squares)).fold(RATE_FLOOR, |most, x| most.max(x.abs()))
}

fn bump(dev: &mut Deviation, value: f64, at: f64) {
    let value = if value.is_nan() { f64::INFINITY } else { value };
    if value > dev.value {
        *dev = Deviation { value, at };
    }
}

/// The continuity of `a`'s `end_a` with `b`'s `end_b`: the gap, the angle
/// between the tangents oriented through the junction (out of `a`, into
/// `b`; a cusp reads π), and the relative deviation of the curvature
/// vectors and of their change along the way. Every `at` is `a`'s end
/// parameter. A zero tangent is refused.
pub fn curve_end_continuity(
    a: &BsplineCurve,
    end_a: CurveEnd,
    b: &BsplineCurve,
    end_b: CurveEnd,
) -> Result<Continuity, ShapeError> {
    let ta = match end_a {
        CurveEnd::Start => a.domain()[0],
        CurveEnd::End => a.domain()[1],
    };
    let tb = match end_b {
        CurveEnd::Start => b.domain()[0],
        CurveEnd::End => b.domain()[1],
    };
    let [pa, d1a, d2a] = a.ders(ta);
    let [pb, d1b, d2b] = b.ders(tb);
    if ![pa, d1a, d2a, pb, d1b, d2b].iter().all(|v| v.is_finite()) {
        return Err(ShapeError::NotFinite);
    }
    if d1a.length() == 0.0 || d1b.length() == 0.0 {
        return Err(ShapeError::Degenerate);
    }
    let oa = if end_a == CurveEnd::End { d1a } else { -d1a };
    let ob = if end_b == CurveEnd::Start { d1b } else { -d1b };
    let ka = curvature_vector(d1a, d2a);
    let kb = curvature_vector(d1b, d2b);
    let rel = (ka - kb).length() / ka.length().max(kb.length()).max(CURVATURE_FLOOR);
    let rate = |c: &BsplineCurve, t: f64, k: DVec3, way: DVec3| {
        let d = curve_derivatives(c, t, 3);
        curvature_change(d[1], d[2], d[3], k) * d[1].dot(way).signum()
    };
    let (ra, rb) = (rate(a, ta, ka, oa), rate(b, tb, kb, ob));
    if !(ra.is_finite() && rb.is_finite()) {
        return Err(ShapeError::NotFinite);
    }
    let measure = rate_measure([ra.length(), rb.length()], [ka.length(), kb.length()]);
    Ok(Continuity {
        gap: Deviation {
            value: pa.distance(pb),
            at: ta,
        },
        angle: Deviation {
            value: angle(oa, ob),
            at: ta,
        },
        curvature: Deviation { value: rel, at: ta },
        rate: Some(Deviation {
            value: (ra - rb).length() / measure,
            at: ta,
        }),
    })
}

/// How the section of a surface square to its tangent plane bends in one
/// direction.
struct Section {
    /// The normal curvature.
    bend: f64,
    /// Its change with the length along the section.
    rate: f64,
}

/// The section at `uv` along the unit tangent `dir`, with the derivatives `d`
/// (as [`BsplineSurface::ders2`]) and the unit normal `n` there; `None` where
/// the first fundamental form is singular.
///
/// The section is a curve `x·dir + z(x)·n` with `z'(0) = 0`, so its curvature
/// is the second derivative of `z` and the change of that the third. Its
/// parameters `w(x)` start along `w'` with `S'w' = dir`; that the section stays
/// in its plane gives `w''`, and then the third derivative of `z` is that of the
/// surface along `w'` and three times its second one along `w'` and `w''`, both
/// on the normal.
fn section(s: &BsplineSurface, uv: DVec2, d: &[DVec3; 6], n: DVec3, dir: DVec3) -> Option<Section> {
    let [_, su, sv, suu, suv, svv] = *d;
    let (e, f, g) = (su.dot(su), su.dot(sv), sv.dot(sv));
    let det = e * g - f * f;
    if !(det > 1e-24 * (e * g).max(f64::MIN_POSITIVE)) {
        return None;
    }
    // The parameters whose step is the tangent part of `x`.
    let step = |x: DVec3| {
        let (bu, bv) = (su.dot(x), sv.dot(x));
        DVec2::new(g * bu - f * bv, e * bv - f * bu) / det
    };
    let second =
        |a: DVec2, b: DVec2| suu * (a.x * b.x) + suv * (a.x * b.y + a.y * b.x) + svv * (a.y * b.y);
    let one = step(dir);
    let bent = second(one, one);
    let two = -step(bent);
    let bend = bent.dot(n);
    let rate = n.dot(s.third_along(uv, one) + 3.0 * second(one, two));
    (bend.is_finite() && rate.is_finite()).then_some(Section { bend, rate })
}

/// The continuity of two faces along their shared edge, sampled at
/// `samples` (at least 2) evenly spaced parameters of `edge`. Each face is
/// its surface and how the edge is found on it ([`EdgeUv`]). At each sample:
/// the gap between the two surface points, the angle between the tangent
/// planes (normals compared without their orientation), and the relative
/// deviation of the normal curvatures across the edge (in each tangent plane,
/// perpendicular to the edge; the normals aligned first) and of the rates at
/// which these change across it. Each `at` is an edge parameter. A surface
/// without a normal at a sample (degenerate there) is
/// [`ShapeError::UndefinedNormal`], not a perfect reading.
pub fn edge_continuity(
    edge: &BsplineCurve,
    faces: [(&BsplineSurface, EdgeUv<'_>); 2],
    samples: usize,
) -> Result<Continuity, ShapeError> {
    let [a, b] = edge.domain();
    if !(a.is_finite() && b.is_finite()) {
        return Err(ShapeError::NotFinite);
    }
    if polygon_length(edge.points()) == 0.0 {
        return Err(ShapeError::Degenerate);
    }
    let mut out = Continuity::default();
    let mut rate = Deviation::default();
    for t in uniform(a, b, samples.max(2)) {
        let [x, tan, _] = edge.ders(t);
        if !x.is_finite() || !tan.is_finite() {
            return Err(ShapeError::NotFinite);
        }
        let mut side = [(DVec2::ZERO, DVec3::ZERO, [DVec3::ZERO; 6]); 2];
        for (k, (s, how)) in faces.iter().enumerate() {
            let uv = match how {
                EdgeUv::Pcurve(pc) => {
                    let [c, d] = pc.domain();
                    pc.eval(c + (d - c) * (t - a) / (b - a))
                }
                EdgeUv::Project => s.project(x),
            };
            if !uv.is_finite() {
                return Err(ShapeError::NotFinite);
            }
            let d = s.ders2(uv);
            let n = s.normal(uv);
            // No normal (the surface is degenerate around the point): the
            // angle across the edge is undefined, never a perfect 0.
            if !(n.is_finite() && n.length() > 0.5) {
                return Err(ShapeError::UndefinedNormal { at: t });
            }
            side[k] = (uv, n, d);
        }
        let (uv1, n1, d1) = side[0];
        let (uv2, mut n2, d2) = side[1];
        bump(&mut out.gap, d1[0].distance(d2[0]), t);
        let th = angle(n1, n2);
        bump(&mut out.angle, th.min(std::f64::consts::PI - th), t);
        if n1.dot(n2) < 0.0 {
            n2 = -n2;
        }
        if tan.length() > 0.0 {
            let across = |k: usize, uv, d: &[DVec3; 6], n: DVec3| {
                section(faces[k].0, uv, d, n, n.cross(tan).normalize_or_zero())
            };
            if let (Some(a), Some(b)) = (across(0, uv1, &d1, n1), across(1, uv2, &d2, n2)) {
                bump(&mut out.curvature, relative(a.bend, b.bend), t);
                let measure = rate_measure([a.rate, b.rate], [a.bend, b.bend]);
                bump(&mut rate, (a.rate - b.rate).abs() / measure, t);
            }
        }
    }
    out.rate = Some(rate);
    Ok(out)
}

const BINOMIALS: [[f64; 4]; 4] = [
    [1.0, 0.0, 0.0, 0.0],
    [1.0, 1.0, 0.0, 0.0],
    [1.0, 2.0, 1.0, 0.0],
    [1.0, 3.0, 3.0, 1.0],
];

impl BsplineSurface {
    /// The third derivative at `uv` along the parameter direction `way`:
    /// `d³/dh³ S(uv + h·way)` at 0, one-sided at knots like
    /// [`BsplineSurface::ders2`].
    fn third_along(&self, uv: DVec2, way: DVec2) -> DVec3 {
        let basis = [0, 1].map(|dir| {
            let (p, n) = (self.degree()[dir], self.count()[dir]);
            let t = self.param(dir, [uv.x, uv.y][dir]);
            let span = find_span(self.knots(dir), p, n, t);
            (span - p, basis_ders_n(self.knots(dir), p, span, t, 3))
        });
        let [(i0, bu), (j0, bv)] = &basis;
        // The derivatives of the homogeneous form along the line.
        let mut a = [DVec3::ZERO; 4];
        let mut w = [0.0; 4];
        for r in 0..=self.degree()[0] {
            for q in 0..=self.degree()[1] {
                let (i, j) = (i0 + r, j0 + q);
                let weight = self.weights().map_or(1.0, |w| w[i * self.count()[1] + j]);
                let point = self.point(i, j) * weight;
                for k in 0..4 {
                    let share: f64 = (0..=k)
                        .map(|u| {
                            let v = k - u;
                            let ways = way.x.powi(u as i32) * way.y.powi(v as i32);
                            BINOMIALS[k][u] * ways * bu[u][r] * bv[v][q]
                        })
                        .sum();
                    a[k] += point * share;
                    w[k] += weight * share;
                }
            }
        }
        let s = a[0] / w[0];
        let s1 = (a[1] - s * w[1]) / w[0];
        let s2 = (a[2] - s1 * (2.0 * w[1]) - s * w[2]) / w[0];
        (a[3] - s2 * (3.0 * w[1]) - s1 * (3.0 * w[2]) - s * w[3]) / w[0]
    }
}
