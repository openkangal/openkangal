// SPDX-License-Identifier: AGPL-3.0-or-later
//! Equations: residuals `f(x) = 0` with analytic gradients, each over a few
//! unknowns (docs/design/solver.md §4). Every sketch or assembly constraint is
//! expressed with these.

use crate::dual::{Dual, Seed, V2};
use crate::ParamId;

/// A point as its two unknowns `(x, y)`.
pub type Point = (ParamId, ParamId);

/// `Σ kᵢ·xᵢ + constant`: a value that may depend on unknowns (a dimension, a
/// radius, a sum of radii, an average).
#[derive(Clone, Debug, PartialEq)]
pub struct Affine {
    pub terms: Vec<(ParamId, f64)>,
    pub constant: f64,
}

impl Affine {
    pub fn value(v: f64) -> Affine {
        Affine {
            terms: Vec::new(),
            constant: v,
        }
    }

    pub fn param(p: ParamId) -> Affine {
        Affine {
            terms: vec![(p, 1.0)],
            constant: 0.0,
        }
    }

    fn eval(&self, x: &[f64]) -> f64 {
        self.constant + self.terms.iter().map(|(p, k)| k * x[p.0]).sum::<f64>()
    }

    /// Adds `factor · ∂self` to the gradient.
    fn grad(&self, factor: f64, out: &mut Vec<(ParamId, f64)>) {
        out.extend(self.terms.iter().map(|(p, k)| (*p, factor * k)));
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    /// `value = 0`. Coincidence, horizontal, vertical, fixed values, midpoints,
    /// equal radii are all linear.
    Linear(Affine),
    /// `‖p − q‖ − d = 0`.
    Distance { p: Point, q: Point, d: Affine },
    /// `‖p₁ − q₁‖ − ‖p₂ − q₂‖ = 0` (equal lengths; an arc's end points equally
    /// far from its centre).
    EqualDistance {
        p1: Point,
        q1: Point,
        p2: Point,
        q2: Point,
    },
    /// Signed distance of `p` from the line through `a`, `b` (positive on the left
    /// of `a → b`) minus `d`. Tangency of a line and a circle, point-line distance.
    PointLine {
        p: Point,
        a: Point,
        b: Point,
        d: Affine,
    },
    /// The angle from direction `a₁ → b₁` to direction `a₂ → b₂`, counter-
    /// clockwise, minus `angle`, wrapped to (−π, π]. Parallel (0 or π),
    /// perpendicular (±π/2) and angle dimensions.
    Angle {
        a1: Point,
        b1: Point,
        a2: Point,
        b2: Point,
        angle: f64,
    },
    /// The projection of `p − q` on a direction, minus `d`. Signed, like
    /// `PointLine`: the caller gives `d` the sign of the side the geometry is on
    /// now, so a solve never flips the points; `d = 0` is allowed (the Jacobian
    /// row never vanishes). Horizontal and vertical distance dimensions, and a
    /// distance along a line.
    DirectedDistance {
        p: Point,
        q: Point,
        along: Along,
        d: Affine,
    },
    /// `p` on the ellipse: `(ρ² − 1)·√(a·b) / 2`, with `ρ² = (x/a)² +
    /// (y/b)²` in the ellipse's frame. Near the curve it is the distance
    /// to it, exactly so for a circle; it is smooth everywhere, the centre
    /// included.
    PointEllipse { p: Point, e: Ellipse },
    /// The line `a → b` tangent to the ellipse: the signed distance of the
    /// centre from the line (positive on its left) minus `side` times the
    /// ellipse's support distance along the line's normal,
    /// `√(a²(n·u)² + b²(n·v)²)`. `side` is +1 (ellipse on the left) or −1.
    LineEllipse {
        a: Point,
        b: Point,
        e: Ellipse,
        side: f64,
    },
    /// The angle from the ellipse's counter-clockwise tangent direction at
    /// `p` (the tangent of the level curve through `p`, so `p` need not lie
    /// on it exactly) to the direction `a → b`, minus `angle`, wrapped to
    /// (−π, π]. Tangency at a joint (0 or π) and the normal through a
    /// point (±π/2).
    EllipseAngle {
        p: Point,
        e: Ellipse,
        a: Point,
        b: Point,
        angle: f64,
    },
    /// The length of the arc from `start` counter-clockwise to `end` around
    /// `center` (radius `‖start − center‖`, sweep in (0, 2π]) minus `d`:
    /// the arc length dimension. The ends are kept equally far from the
    /// centre by the arc's own equation.
    ArcLength {
        center: Point,
        start: Point,
        end: Point,
        d: Affine,
    },
    /// The residuals of `parts` together, minus `d`: the length of a chain
    /// from the lengths of its elements.
    Sum { parts: Vec<Kind>, d: Affine },
    /// Any smooth residual of some unknowns, given as a function of their
    /// values (in the order of `params`); its gradient is taken by central
    /// differences. For geometry the closed forms above do not cover: a
    /// point on a spline, the offset of a free curve.
    Numeric { params: Vec<ParamId>, f: Numeric },
}

/// The function of a [`Kind::Numeric`] equation. Two are equal only when
/// they are the same one.
#[derive(Clone)]
pub struct Numeric(pub std::sync::Arc<dyn Fn(&[f64]) -> f64 + Send + Sync>);

impl std::fmt::Debug for Numeric {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Numeric")
    }
}

impl PartialEq for Numeric {
    fn eq(&self, other: &Self) -> bool {
        std::sync::Arc::ptr_eq(&self.0, &other.0)
    }
}

/// An ellipse as its unknowns: the centre, the end of its first semi-axis
/// (so `‖major − center‖` is that semi-axis and its direction the axis)
/// and the second semi-axis, a quarter turn counter-clockwise from the
/// first.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ellipse {
    pub center: Point,
    pub major: Point,
    pub minor: ParamId,
}

/// The direction a [`Kind::DirectedDistance`] is measured along.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Along {
    /// The sketch x axis.
    Horizontal,
    /// The sketch y axis.
    Vertical,
    /// The unit direction of the line `a → b`; its end points are unknowns too.
    Line { a: Point, b: Point },
}

/// The signed distance of `p` from `q` measured along `along` (the projection of
/// `p − q` on the direction), for callers that pick the sign of a directed
/// dimension from the current geometry.
pub fn directed_value(x: &[f64], p: &Point, q: &Point, along: &Along) -> f64 {
    directed(x, p, q, along, &mut Vec::new())
}

/// One equation of a system.
#[derive(Clone, Debug, PartialEq)]
pub struct Equation {
    pub kind: Kind,
    /// The caller's name for the constraint this equation belongs to; diagnosis
    /// reports constraints by tag.
    pub tag: u32,
    /// Below 1 for soft equations (drag targets): they yield to the others and
    /// are left out of the diagnosis.
    pub weight: f64,
}

impl Equation {
    pub fn new(kind: Kind, tag: u32) -> Equation {
        Equation {
            kind,
            tag,
            weight: 1.0,
        }
    }

    pub fn soft(kind: Kind, tag: u32, weight: f64) -> Equation {
        Equation { kind, tag, weight }
    }

    pub fn is_soft(&self) -> bool {
        self.weight < 1.0
    }

    /// The unknowns this equation reads.
    pub fn params(&self) -> Vec<ParamId> {
        let mut out = self.kind.reads();
        out.sort();
        out.dedup();
        out
    }

    /// The weighted residual and its gradient (entries may repeat a parameter;
    /// they add up).
    pub fn eval(&self, x: &[f64]) -> (f64, Vec<(ParamId, f64)>) {
        let (f, mut g) = self.kind.eval(x);
        if self.weight != 1.0 {
            g.iter_mut().for_each(|e| e.1 *= self.weight);
        }
        (f * self.weight, g)
    }
}

fn at(x: &[f64], p: &Point) -> (f64, f64) {
    (x[p.0 .0], x[p.1 .0])
}

/// Unit vector from `q` to `p` and the distance; a fixed direction when they
/// coincide, so the gradient never vanishes.
fn unit(p: (f64, f64), q: (f64, f64)) -> ((f64, f64), f64) {
    let (dx, dy) = (p.0 - q.0, p.1 - q.1);
    let len = (dx * dx + dy * dy).sqrt();
    if len < 1e-300 {
        ((1.0, 0.0), 0.0)
    } else {
        ((dx / len, dy / len), len)
    }
}

fn push_point(out: &mut Vec<(ParamId, f64)>, p: &Point, gx: f64, gy: f64) {
    out.push((p.0, gx));
    out.push((p.1, gy));
}

/// The projection of `p − q` on `along`, and its gradient pushed on `g`.
fn directed(x: &[f64], p: &Point, q: &Point, along: &Along, g: &mut Vec<(ParamId, f64)>) -> f64 {
    let (pp, pq) = (at(x, p), at(x, q));
    let v = (pp.0 - pq.0, pp.1 - pq.1);
    let u = match along {
        Along::Horizontal => (1.0, 0.0),
        Along::Vertical => (0.0, 1.0),
        Along::Line { a, b } => {
            let (pa, pb) = (at(x, a), at(x, b));
            let (u, len) = unit(pb, pa);
            if len > 0.0 {
                // ∂(v·u)/∂b = (v − (v·u)u) / len, and the opposite for a.
                let s = v.0 * u.0 + v.1 * u.1;
                let w = ((v.0 - s * u.0) / len, (v.1 - s * u.1) / len);
                push_point(g, b, w.0, w.1);
                push_point(g, a, -w.0, -w.1);
            }
            u
        }
    };
    push_point(g, p, u.0, u.1);
    push_point(g, q, -u.0, -u.1);
    v.0 * u.0 + v.1 * u.1
}

/// Wraps an angle to (−π, π].
fn wrap(a: f64) -> f64 {
    let tau = std::f64::consts::TAU;
    let mut a = a % tau;
    if a <= -std::f64::consts::PI {
        a += tau;
    } else if a > std::f64::consts::PI {
        a -= tau;
    }
    a
}

impl Kind {
    /// The unknowns the residual reads, some of them twice.
    fn reads(&self) -> Vec<ParamId> {
        let mut out = Vec::new();
        let pt = |p: &Point, out: &mut Vec<ParamId>| out.extend([p.0, p.1]);
        let af = |a: &Affine, out: &mut Vec<ParamId>| out.extend(a.terms.iter().map(|t| t.0));
        let ell = |e: &Ellipse, out: &mut Vec<ParamId>| {
            out.extend([e.center.0, e.center.1, e.major.0, e.major.1, e.minor])
        };
        match self {
            Kind::Linear(a) => af(a, &mut out),
            Kind::Distance { p, q, d } => {
                pt(p, &mut out);
                pt(q, &mut out);
                af(d, &mut out);
            }
            Kind::EqualDistance { p1, q1, p2, q2 } => {
                for p in [p1, q1, p2, q2] {
                    pt(p, &mut out);
                }
            }
            Kind::PointLine { p, a, b, d } => {
                for q in [p, a, b] {
                    pt(q, &mut out);
                }
                af(d, &mut out);
            }
            Kind::Angle { a1, b1, a2, b2, .. } => {
                for p in [a1, b1, a2, b2] {
                    pt(p, &mut out);
                }
            }
            Kind::DirectedDistance { p, q, along, d } => {
                pt(p, &mut out);
                pt(q, &mut out);
                if let Along::Line { a, b } = along {
                    pt(a, &mut out);
                    pt(b, &mut out);
                }
                af(d, &mut out);
            }
            Kind::PointEllipse { p, e } => {
                pt(p, &mut out);
                ell(e, &mut out);
            }
            Kind::LineEllipse { a, b, e, .. } => {
                pt(a, &mut out);
                pt(b, &mut out);
                ell(e, &mut out);
            }
            Kind::EllipseAngle { p, e, a, b, .. } => {
                for q in [p, a, b] {
                    pt(q, &mut out);
                }
                ell(e, &mut out);
            }
            Kind::ArcLength {
                center,
                start,
                end,
                d,
            } => {
                for q in [center, start, end] {
                    pt(q, &mut out);
                }
                af(d, &mut out);
            }
            Kind::Sum { parts, d } => {
                parts.iter().for_each(|k| out.extend(k.reads()));
                af(d, &mut out);
            }
            Kind::Numeric { params, .. } => out.extend(params),
        }
        out
    }

    fn eval(&self, x: &[f64]) -> (f64, Vec<(ParamId, f64)>) {
        let mut g = Vec::new();
        let f = match self {
            Kind::Numeric { params, f } => {
                let mut v: Vec<f64> = params.iter().map(|p| x[p.0]).collect();
                let r = (f.0)(&v);
                for (i, p) in params.iter().enumerate() {
                    let at = v[i];
                    let h = 1.0e-6 * at.abs().max(1.0);
                    v[i] = at + h;
                    let up = (f.0)(&v);
                    v[i] = at - h;
                    let down = (f.0)(&v);
                    v[i] = at;
                    g.push((*p, (up - down) / (2.0 * h)));
                }
                r
            }
            Kind::Sum { parts, d } => {
                let mut sum = -d.eval(x);
                for part in parts {
                    let (v, part) = part.eval(x);
                    sum += v;
                    g.extend(part);
                }
                d.grad(-1.0, &mut g);
                sum
            }
            Kind::Linear(a) => {
                a.grad(1.0, &mut g);
                a.eval(x)
            }
            Kind::Distance { p, q, d } => {
                let (u, len) = unit(at(x, p), at(x, q));
                push_point(&mut g, p, u.0, u.1);
                push_point(&mut g, q, -u.0, -u.1);
                d.grad(-1.0, &mut g);
                len - d.eval(x)
            }
            Kind::EqualDistance { p1, q1, p2, q2 } => {
                let (u1, l1) = unit(at(x, p1), at(x, q1));
                let (u2, l2) = unit(at(x, p2), at(x, q2));
                push_point(&mut g, p1, u1.0, u1.1);
                push_point(&mut g, q1, -u1.0, -u1.1);
                push_point(&mut g, p2, -u2.0, -u2.1);
                push_point(&mut g, q2, u2.0, u2.1);
                l1 - l2
            }
            Kind::PointLine { p, a, b, d } => {
                let (pp, pa, pb) = (at(x, p), at(x, a), at(x, b));
                let (ex, ey) = (pb.0 - pa.0, pb.1 - pa.1);
                let len2 = ex * ex + ey * ey;
                if len2 >= 1e-300 {
                    let len = len2.sqrt();
                    let c = ex * (pp.1 - pa.1) - ey * (pp.0 - pa.0);
                    // ∂c and ∂len with respect to each point.
                    let dc_p = (-ey, ex);
                    let dc_a = (pb.1 - pp.1, pp.0 - pb.0);
                    let dc_b = (pp.1 - pa.1, pa.0 - pp.0);
                    let dl_b = (ex / len, ey / len);
                    // Divided twice: len*len may underflow where len does not.
                    let k = (c / len) / len;
                    push_point(&mut g, p, dc_p.0 / len, dc_p.1 / len);
                    push_point(
                        &mut g,
                        a,
                        dc_a.0 / len + k * dl_b.0,
                        dc_a.1 / len + k * dl_b.1,
                    );
                    push_point(
                        &mut g,
                        b,
                        dc_b.0 / len - k * dl_b.0,
                        dc_b.1 / len - k * dl_b.1,
                    );
                    d.grad(-1.0, &mut g);
                    c / len - d.eval(x)
                } else {
                    // The line's ends coincide (or are not finite): it has no
                    // direction, so the distance is the one to its point.
                    let (u, len) = unit(pp, pa);
                    push_point(&mut g, p, u.0, u.1);
                    push_point(&mut g, a, -u.0, -u.1);
                    d.grad(-1.0, &mut g);
                    len - d.eval(x)
                }
            }
            Kind::Angle {
                a1,
                b1,
                a2,
                b2,
                angle,
            } => {
                let (pa1, pb1, pa2, pb2) = (at(x, a1), at(x, b1), at(x, a2), at(x, b2));
                let e1 = (pb1.0 - pa1.0, pb1.1 - pa1.1);
                let e2 = (pb2.0 - pa2.0, pb2.1 - pa2.1);
                let cross = e1.0 * e2.1 - e1.1 * e2.0;
                let dot = e1.0 * e2.0 + e1.1 * e2.1;
                let n = (cross * cross + dot * dot).max(1e-300);
                // dθ = (dot·dcross − cross·ddot) / (dot² + cross²)
                let d_e1 = (
                    (dot * e2.1 - cross * e2.0) / n,
                    (dot * -e2.0 - cross * e2.1) / n,
                );
                let d_e2 = (
                    (dot * -e1.1 - cross * e1.0) / n,
                    (dot * e1.0 - cross * e1.1) / n,
                );
                push_point(&mut g, b1, d_e1.0, d_e1.1);
                push_point(&mut g, a1, -d_e1.0, -d_e1.1);
                push_point(&mut g, b2, d_e2.0, d_e2.1);
                push_point(&mut g, a2, -d_e2.0, -d_e2.1);
                wrap(cross.atan2(dot) - angle)
            }
            Kind::DirectedDistance { p, q, along, d } => {
                let value = directed(x, p, q, along, &mut g);
                d.grad(-1.0, &mut g);
                value - d.eval(x)
            }
            Kind::PointEllipse { p, e } => {
                let mut s = Seed::new(x);
                let p = s.point(*p);
                let f = frame(&mut s, e);
                let (u, v) = f.local(p);
                let rho2 = u * u + v * v;
                let r = (rho2 - Dual::constant(1.0)) * (f.a * f.b).sqrt() * 0.5;
                g = r.entries(&s.ids);
                r.v
            }
            Kind::LineEllipse { a, b, e, side } => {
                let mut s = Seed::new(x);
                let (a, b) = (s.point(*a), s.point(*b));
                let f = frame(&mut s, e);
                let dir = b.sub(a);
                let len = dir.length();
                // The line's unit left normal, in the ellipse's frame.
                let n = dir.perp();
                let (nu, nv) = (n.dot(f.u) / len, n.dot(f.v) / len);
                let support = ((f.a * nu) * (f.a * nu) + (f.b * nv) * (f.b * nv)).sqrt();
                let dist = dir.cross(f.c.sub(a)) / len;
                let r = dist - support * *side;
                g = r.entries(&s.ids);
                r.v
            }
            Kind::EllipseAngle { p, e, a, b, angle } => {
                let mut s = Seed::new(x);
                let p = s.point(*p);
                let f = frame(&mut s, e);
                let (a, b) = (s.point(*a), s.point(*b));
                // The outward normal of the level curve through p, and the
                // tangent a quarter turn counter-clockwise from it.
                let (pu, pv) = f.local(p);
                let normal = f.u.scale(pu / f.a).add(f.v.scale(pv / f.b));
                let t = normal.perp();
                let d = b.sub(a);
                let r = t.cross(d).atan2(t.dot(d));
                let w = wrap(r.v - angle);
                g = r.entries(&s.ids);
                w
            }
            Kind::ArcLength {
                center,
                start,
                end,
                d,
            } => {
                let mut s = Seed::new(x);
                let c = s.point(*center);
                let (u, v) = (s.point(*start).sub(c), s.point(*end).sub(c));
                let mut sweep = u.cross(v).atan2(u.dot(v));
                // Counter-clockwise from start to end: (0, 2π].
                if sweep.v <= 0.0 {
                    sweep = sweep + Dual::constant(std::f64::consts::TAU);
                }
                let r = sweep * u.length();
                g = r.entries(&s.ids);
                d.grad(-1.0, &mut g);
                r.v - d.eval(x)
            }
        };
        (f, g)
    }
}

/// An ellipse's frame as duals: centre, unit axes, semi-axes.
struct DualFrame {
    c: V2,
    u: V2,
    v: V2,
    a: Dual,
    b: Dual,
}

impl DualFrame {
    /// `p` in the ellipse's frame, each coordinate divided by its
    /// semi-axis.
    fn local(&self, p: V2) -> (Dual, Dual) {
        let w = p.sub(self.c);
        (w.dot(self.u) / self.a, w.dot(self.v) / self.b)
    }
}

fn frame(s: &mut Seed, e: &Ellipse) -> DualFrame {
    let c = s.point(e.center);
    let m = s.point(e.major);
    let b = s.scalar(e.minor);
    let d = m.sub(c);
    let a = d.length();
    let inv = Dual::constant(1.0) / a;
    let u = d.scale(inv);
    DualFrame {
        c,
        u,
        v: u.perp(),
        a,
        b,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(i: usize) -> ParamId {
        ParamId(i)
    }

    fn pt(i: usize) -> Point {
        (p(2 * i), p(2 * i + 1))
    }

    /// Analytic gradients match central differences at random points.
    #[test]
    fn gradients_match_finite_differences() {
        let kinds = [
            Kind::Linear(Affine {
                terms: vec![(p(0), 1.0), (p(3), -2.0)],
                constant: 0.5,
            }),
            Kind::Distance {
                p: pt(0),
                q: pt(1),
                d: Affine::param(p(8)),
            },
            Kind::EqualDistance {
                p1: pt(0),
                q1: pt(1),
                p2: pt(2),
                q2: pt(3),
            },
            Kind::PointLine {
                p: pt(0),
                a: pt(1),
                b: pt(2),
                d: Affine {
                    terms: vec![(p(8), -1.0)],
                    constant: 0.3,
                },
            },
            Kind::Angle {
                a1: pt(0),
                b1: pt(1),
                a2: pt(2),
                b2: pt(3),
                angle: 0.7,
            },
            Kind::DirectedDistance {
                p: pt(0),
                q: pt(1),
                along: Along::Horizontal,
                d: Affine::param(p(8)),
            },
            Kind::DirectedDistance {
                p: pt(0),
                q: pt(1),
                along: Along::Vertical,
                d: Affine::value(2.0),
            },
            Kind::DirectedDistance {
                p: pt(0),
                q: pt(1),
                along: Along::Line { a: pt(2), b: pt(3) },
                d: Affine::param(p(8)),
            },
            Kind::PointEllipse {
                p: pt(0),
                e: Ellipse {
                    center: pt(1),
                    major: pt(2),
                    minor: p(8),
                },
            },
            Kind::LineEllipse {
                a: pt(0),
                b: pt(3),
                e: Ellipse {
                    center: pt(1),
                    major: pt(2),
                    minor: p(8),
                },
                side: -1.0,
            },
            Kind::EllipseAngle {
                p: pt(0),
                e: Ellipse {
                    center: pt(1),
                    major: pt(2),
                    minor: p(8),
                },
                a: pt(3),
                b: (p(1), p(6)),
                angle: 0.4,
            },
            Kind::ArcLength {
                center: pt(0),
                start: pt(1),
                end: pt(2),
                d: Affine::param(p(8)),
            },
            Kind::Sum {
                parts: vec![
                    Kind::Distance {
                        p: pt(0),
                        q: pt(1),
                        d: Affine::value(0.0),
                    },
                    Kind::ArcLength {
                        center: pt(2),
                        start: pt(1),
                        end: pt(3),
                        d: Affine::value(0.0),
                    },
                ],
                d: Affine::param(p(8)),
            },
        ];
        let mut seed = 99u64;
        let mut rnd = || {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((seed >> 11) as f64 / (1u64 << 53) as f64) * 20.0 - 10.0
        };
        for kind in &kinds {
            let eq = Equation::new(kind.clone(), 0);
            for _ in 0..50 {
                let x: Vec<f64> = (0..9).map(|_| rnd()).collect();
                let (_, g) = eq.eval(&x);
                let mut analytic = [0.0; 9];
                for (q, v) in g {
                    analytic[q.0] += v;
                }
                for i in 0..9 {
                    let h = 1e-6;
                    let (mut xp, mut xm) = (x.clone(), x.clone());
                    xp[i] += h;
                    xm[i] -= h;
                    let numeric = (eq.eval(&xp).0 - eq.eval(&xm).0) / (2.0 * h);
                    assert!(
                        (numeric - analytic[i]).abs() < 1e-5 * (1.0 + numeric.abs()),
                        "{kind:?} d/dx{i}: numeric {numeric}, analytic {}",
                        analytic[i]
                    );
                }
            }
        }
    }

    #[test]
    fn signs_and_wrapping() {
        // p = (0, 1) is on the left of a → b = (0,0) → (1,0): distance +1.
        let x = [0.0, 1.0, 0.0, 0.0, 1.0, 0.0];
        let eq = Equation::new(
            Kind::PointLine {
                p: pt(0),
                a: pt(1),
                b: pt(2),
                d: Affine::value(0.0),
            },
            0,
        );
        assert!((eq.eval(&x).0 - 1.0).abs() < 1e-15);
        // Angle from x axis to y axis is +π/2; asking for −π/2 gives π (wrapped).
        let x = [0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];
        let angle = |a: f64| {
            Equation::new(
                Kind::Angle {
                    a1: pt(0),
                    b1: pt(1),
                    a2: pt(2),
                    b2: pt(3),
                    angle: a,
                },
                0,
            )
            .eval(&x)
            .0
        };
        assert!(angle(std::f64::consts::FRAC_PI_2).abs() < 1e-15);
        assert!((angle(-std::f64::consts::FRAC_PI_2) - std::f64::consts::PI).abs() < 1e-15);
        assert_eq!(wrap(3.0 * std::f64::consts::PI), std::f64::consts::PI);
    }

    #[test]
    fn coincident_points_still_have_a_gradient() {
        let eq = Equation::new(
            Kind::Distance {
                p: pt(0),
                q: pt(1),
                d: Affine::value(5.0),
            },
            0,
        );
        let (f, g) = eq.eval(&[1.0, 1.0, 1.0, 1.0]);
        assert_eq!(f, -5.0);
        assert!(g.iter().any(|(_, v)| *v != 0.0));
    }
}
