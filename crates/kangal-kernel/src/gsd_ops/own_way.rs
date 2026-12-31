// SPDX-License-Identifier: AGPL-3.0-or-later
//! The way a surface or a curve goes on by itself: its own equation past the
//! border (docs/design/gsd-offset-extrapolate-blend.md §2, "Three ways to
//! bend"). A plane, a cylinder and their like are the same everywhere; a
//! free-form one goes on by the polynomial of its last span, a short way only,
//! for it runs wild farther out.

use super::normal_curvature;
use crate::bspline::BsplineCurve;
use crate::curve::Curve;
use crate::surface::Surface;
use crate::tol;
use crate::wireframe::Piece;
use glam::{DVec2, DVec3, DVec4};
use std::sync::Arc;

/// A free-form surface or curve goes on by at most this share of its last
/// span.
pub(super) const SPAN: f64 = 0.3;

/// Gauss places and weights on `[-1, 1]`.
const GAUSS: [(f64, f64); 5] = [
    (0.0, 0.568_888_888_888_888_9),
    (0.538_469_310_105_683_1, 0.478_628_670_499_366_5),
    (-0.538_469_310_105_683_1, 0.478_628_670_499_366_5),
    (0.906_179_845_938_664, 0.236_926_885_056_189_1),
    (-0.906_179_845_938_664, 0.236_926_885_056_189_1),
];

/// `f` summed over `[a, b]`.
pub(super) fn integral<T>(a: f64, b: f64, f: impl Fn(f64) -> T) -> T
where
    T: std::ops::Mul<f64, Output = T> + std::iter::Sum,
{
    let (mid, half) = (0.5 * (a + b), 0.5 * (b - a));
    GAUSS
        .iter()
        .map(|&(x, w)| f(mid + half * x) * (w * half))
        .sum()
}

/// What goes on by its own equation, run through by a parameter from 0 at the
/// border.
pub(super) enum Own<'a> {
    Surface {
        surface: &'a Surface,
        from: DVec2,
        /// Of unit speed at the border.
        along: DVec2,
        most: f64,
    },
    /// The last span of a free-form curve as a Bezier net `(w p, w)`, its end
    /// at the parameter 1.
    Net { net: Vec<DVec4>, most: f64 },
    /// A curve that is one everywhere, from the parameter `from` in the sense
    /// `sign`.
    Curve {
        curve: &'a Curve,
        from: f64,
        sign: f64,
        most: f64,
    },
}

impl<'a> Own<'a> {
    /// `surface` from `from` on in its tangent direction `w` (unit).
    pub fn surface(surface: &'a Surface, from: DVec2, w: DVec3) -> Option<Own<'a>> {
        let [su, sv] = surface.d1(from);
        let (e, f, g) = (su.dot(su), su.dot(sv), sv.dot(sv));
        let det = e * g - f * f;
        if det.is_nan() || det <= 1e-24 {
            return None;
        }
        let (wu, wv) = (w.dot(su), w.dot(sv));
        let along = DVec2::new(g * wu - f * wv, e * wv - f * wu) / det;
        let mut most = f64::INFINITY;
        if let Surface::Bspline(b) = surface {
            for dir in 0..2 {
                let step = along[dir];
                if b.periodic()[dir] || step.abs() <= 1e-12 {
                    continue;
                }
                let breaks = b.breaks(dir);
                let n = breaks.len();
                let (end, span) = if step > 0.0 {
                    (breaks[n - 1], breaks[n - 1] - breaks[n - 2])
                } else {
                    (breaks[0], breaks[1] - breaks[0])
                };
                let past = b.extension(dir).min(SPAN * span);
                most = most.min(((end - from[dir]) / step).max(0.0) + past / step.abs());
            }
        } else if !matches!(
            surface,
            Surface::Plane(_)
                | Surface::Cylinder(_)
                | Surface::Cone(_)
                | Surface::Sphere(_)
                | Surface::Torus(_)
        ) {
            // A sweep or an extruded spline ends where its curves do.
            return None;
        }
        Some(Own::Surface {
            surface,
            from,
            along,
            most,
        })
    }

    /// `curve` past the end of its `range`, or before it (`at_start`).
    pub fn curve(curve: &'a Curve, range: [f64; 2], at_start: bool) -> Option<Own<'a>> {
        let free = match curve {
            Curve::Bspline(b) => Some((**b).clone()),
            Curve::Line(_) | Curve::Circle(_) | Curve::Ellipse(_) => None,
            _ => return None,
        };
        let Some(free) = free else {
            // As far as the curve is long already: a circle closes.
            let turn = curve.period().map(|w| w - (range[1] - range[0]));
            return Some(Own::Curve {
                curve,
                from: range[usize::from(!at_start)],
                sign: if at_start { -1.0 } else { 1.0 },
                most: turn.unwrap_or(f64::INFINITY),
            });
        };
        let cut = free.segment(range[0], range[1]).ok()?;
        let cut = if at_start { cut.reversed() } else { cut };
        let last = cut.bezier_segments().pop()?;
        let net = (last.points().iter().enumerate())
            .map(|(i, p)| (*p * last.weight(i)).extend(last.weight(i)))
            .collect();
        Some(Own::Net { net, most: SPAN })
    }

    pub fn most(&self) -> f64 {
        match self {
            Own::Surface { most, .. } | Own::Net { most, .. } | Own::Curve { most, .. } => *most,
        }
    }

    /// The place and the derivative at the parameter `t`.
    pub fn eval(&self, t: f64) -> (DVec3, DVec3) {
        match self {
            Own::Surface {
                surface,
                from,
                along,
                ..
            } => {
                let uv = *from + *along * t;
                let [su, sv] = surface.d1(uv);
                (surface.eval(uv), su * along.x + sv * along.y)
            }
            Own::Net { net, .. } => {
                let (mut q, x) = (net.clone(), 1.0 + t);
                while q.len() > 2 {
                    q = (q.windows(2)).map(|w| w[0].lerp(w[1], x)).collect();
                }
                let slope = (q[1] - q[0]) * (net.len() - 1) as f64;
                let h = q[0].lerp(q[1], x);
                let p = h.truncate() / h.w;
                (p, (slope.truncate() - p * slope.w) / h.w)
            }
            Own::Curve {
                curve, from, sign, ..
            } => (
                curve.eval(from + sign * t),
                curve.d1(from + sign * t) * *sign,
            ),
        }
    }

    /// The length from the border to the parameter `t`.
    pub fn length(&self, t: f64) -> f64 {
        integral(0.0, t, |x| self.eval(x).1.length())
    }

    /// The parameter after the length `s`.
    pub fn after(&self, s: f64) -> f64 {
        let speed = self.eval(0.0).1.length().max(1e-300);
        let mut t = (s / speed).min(self.most());
        for _ in 0..12 {
            let step = (self.length(t) - s) / self.eval(t).1.length().max(1e-300);
            t = (t - step).clamp(0.0, self.most());
            if step.abs() * speed <= 1e-3 * tol::LINEAR {
                break;
            }
        }
        t
    }

    /// Whether the bend at the parameter `t` is still like the one at the
    /// border: not over three times it, but for a turn nobody sees.
    pub fn tame(&self, t: f64) -> bool {
        let Own::Surface {
            surface,
            from,
            along,
            ..
        } = self
        else {
            return true;
        };
        let bend = |x: f64| {
            let uv = *from + *along * x;
            let (_, way) = self.eval(x);
            normal_curvature(surface, uv, surface.normal(uv), way.normalize_or_zero())
                .unwrap_or(f64::INFINITY)
                .abs()
        };
        let long = self.length(t);
        bend(t) * long <= 3.0 * bend(0.0) * long + 0.1
    }

    /// The way up to the parameter `t` as a curve, where that is exact.
    pub fn piece(&self, t: f64) -> Option<Piece> {
        match self {
            Own::Surface { .. } => None,
            Own::Curve {
                curve, from, sign, ..
            } if *sign > 0.0 => Some(((*curve).clone(), [*from, from + t])),
            Own::Curve { curve, from, .. } => {
                let (c, r) = curve.reversed_over([from - t, *from]);
                Some((c, r))
            }
            Own::Net { net, .. } => {
                let p = net.len() - 1;
                // The net of the stretch from 1 to 1 + t: its place `i` takes
                // `i` steps at the far end and the others at the near one.
                let place = |i: usize| {
                    let mut q = net.clone();
                    for r in 0..p {
                        let x = if r < p - i { 1.0 } else { 1.0 + t };
                        q = (q.windows(2)).map(|w| w[0].lerp(w[1], x)).collect();
                    }
                    q[0]
                };
                let made: Vec<DVec4> = (0..=p).map(place).collect();
                if made.iter().any(|h| h.w <= 0.2 * net[p].w) {
                    return None;
                }
                let weights = made.iter().map(|h| h.w).collect();
                let points = made.iter().map(|h| h.truncate() / h.w).collect();
                let c = BsplineCurve::bezier(points, Some(weights)).ok()?;
                let range = c.domain();
                Some((Curve::Bspline(Arc::new(c)), range))
            }
        }
    }
}
