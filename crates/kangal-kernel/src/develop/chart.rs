// SPDX-License-Identifier: AGPL-3.0-or-later
//! The flat pictures of the developable surfaces (docs/design/develop.md):
//! maps of their parameters into a plane that keep lengths, angles and the
//! side the surface faces.

use super::ruled::{find, Found, Ruled};
use super::DevelopError;
use crate::bspline::BsplineCurve2;
use crate::curve::nearest_periodic;
use crate::surface::Surface;
use crate::tol;
use glam::{DVec2, DVec3};
use std::f64::consts::TAU;
use std::sync::Arc;

/// The tolerance of a length along a profile.
const LENGTH: f64 = 1e-3 * tol::LINEAR;

#[derive(Clone, Debug)]
pub(super) enum Chart {
    Plane,
    /// `(r·u, v)`.
    Cylinder {
        radius: f64,
    },
    /// The fan round the tip: at the angle `u·sin α` from the `y` axis, as far
    /// from the tip as the point is. `up`: the tip is at the low end of `v`.
    Cone {
        tip: f64,
        sin: f64,
        cos: f64,
        up: bool,
    },
    /// `(length along the profile, v)`.
    Profile(Arc<Profile>),
    /// A free-form surface that is flat: the coordinates in its plane.
    Flat {
        surface: Surface,
        origin: DVec3,
        x: DVec3,
        y: DVec3,
    },
    /// One that bends one way, by its rulings.
    Ruled(Arc<Ruled>),
}

/// A profile with the length to every knot of it.
#[derive(Debug)]
pub(super) struct Profile {
    curve: Arc<BsplineCurve2>,
    /// The knots and the length up to each.
    knots: Vec<(f64, f64)>,
}

impl Profile {
    fn new(curve: &Arc<BsplineCurve2>) -> Profile {
        let mut length = 0.0;
        let breaks = curve.breaks();
        let mut knots = vec![(breaks[0], 0.0)];
        for w in breaks.windows(2) {
            length += curve.length_between(w[0], w[1], LENGTH);
            knots.push((w[1], length));
        }
        Profile {
            curve: curve.clone(),
            knots,
        }
    }

    fn whole(&self) -> f64 {
        self.knots[self.knots.len() - 1].1
    }

    /// The whole turns before `x` and what is left of it, for a closed
    /// profile of the given period.
    fn turns(&self, x: f64, period: f64) -> (f64, f64) {
        let n = if self.curve.is_periodic() {
            (x / period).floor()
        } else {
            0.0
        };
        (n, x - n * period)
    }

    fn length_to(&self, u: f64) -> f64 {
        let (a, b) = (self.knots[0].0, self.knots[self.knots.len() - 1].0);
        let (n, u) = self.turns(u - a, b - a);
        let u = a + u;
        let k = self.knots.partition_point(|k| k.0 <= u).max(1) - 1;
        let (at, length) = self.knots[k];
        let rest = if u > at {
            self.curve.length_between(at, u, LENGTH)
        } else {
            0.0
        };
        n * self.whole() + length + rest
    }

    /// The parameter at a length, `None` past the ends of an open profile.
    fn at_length(&self, s: f64) -> Option<f64> {
        let (a, b) = (self.knots[0].0, self.knots[self.knots.len() - 1].0);
        let whole = self.whole();
        let (n, s) = self.turns(s, whole);
        if s < -tol::LINEAR || s > whole + tol::LINEAR {
            return None;
        }
        let s = s.clamp(0.0, whole);
        let k = (self.knots.partition_point(|k| k.1 <= s)).clamp(1, self.knots.len() - 1);
        let ((mut lo, from), (mut hi, to)) = (self.knots[k - 1], self.knots[k]);
        let start = lo;
        let mut u = lo + (hi - lo) * (s - from) / (to - from);
        for _ in 0..40 {
            let off = from + self.curve.length_between(start, u, LENGTH) - s;
            if off.abs() <= LENGTH {
                break;
            }
            if off > 0.0 {
                hi = u;
            } else {
                lo = u;
            }
            let next = u - off / self.curve.d1(u).length();
            u = if next > lo && next < hi {
                next
            } else {
                0.5 * (lo + hi)
            };
        }
        Some(u + n * (b - a))
    }
}

impl Chart {
    /// Refused for a surface that cannot be laid flat.
    pub fn of(surface: &Surface) -> Result<Chart, DevelopError> {
        Ok(match surface {
            Surface::Plane(_) => Chart::Plane,
            Surface::Cylinder(c) => Chart::Cylinder { radius: c.radius },
            Surface::Cone(c) => Chart::Cone {
                tip: c.apex_v(),
                sin: c.half_angle.abs().sin(),
                cos: c.half_angle.cos(),
                up: c.half_angle > 0.0,
            },
            Surface::Extrusion(x) => Chart::Profile(Arc::new(Profile::new(&x.curve))),
            Surface::Sweep(_) | Surface::Bspline(_) => match find(surface)? {
                Found::Flat { origin, x, y } => Chart::Flat {
                    surface: surface.clone(),
                    origin,
                    x,
                    y,
                },
                Found::Ruled(r) => Chart::Ruled(Arc::from(r)),
            },
            Surface::Sphere(_) | Surface::Torus(_) => return Err(DevelopError::NotDevelopable),
        })
    }

    /// The flat place of the parameters `uv`; `None` at a cone's tip.
    pub fn flat(&self, uv: DVec2) -> Option<DVec2> {
        Some(match self {
            Chart::Plane => uv,
            Chart::Cylinder { radius } => DVec2::new(radius * uv.x, uv.y),
            Chart::Cone { tip, sin, cos, up } => {
                let from_tip = (uv.y - tip).abs() / cos;
                if from_tip <= tol::LINEAR {
                    return None;
                }
                let (s, c) = (uv.x * sin).sin_cos();
                from_tip * DVec2::new(s, if *up { c } else { -c })
            }
            Chart::Profile(p) => DVec2::new(p.length_to(uv.x), uv.y),
            Chart::Flat {
                surface,
                origin,
                x,
                y,
            } => {
                let p = surface.eval(uv) - *origin;
                DVec2::new(p.dot(*x), p.dot(*y))
            }
            Chart::Ruled(r) => r.flat(uv),
        })
    }

    /// The parameters of the flat place `q`, an angle that nearest to `near`;
    /// `None` where the surface has no such place.
    pub fn rolled(&self, q: DVec2, near: f64) -> Option<DVec2> {
        Some(match self {
            Chart::Plane => q,
            Chart::Cylinder { radius } => DVec2::new(q.x / radius, q.y),
            Chart::Cone { tip, sin, cos, up } => {
                let from_tip = q.length();
                if from_tip <= tol::LINEAR {
                    return None;
                }
                let turned = q.x.atan2(if *up { q.y } else { -q.y });
                let along = from_tip * cos;
                DVec2::new(
                    nearest_periodic(turned, near * sin, TAU) / sin,
                    if *up { tip + along } else { tip - along },
                )
            }
            Chart::Profile(p) => DVec2::new(p.at_length(q.x)?, q.y),
            Chart::Flat {
                surface,
                origin,
                x,
                y,
            } => {
                let p = *origin + *x * q.x + *y * q.y;
                let (uv, foot) = surface.closest(p);
                let square = x.cross(*y);
                // Beside it, not above it: the surface ends before.
                if (foot - p).reject_from_normalized(square).length() > tol::LINEAR {
                    return None;
                }
                uv
            }
            Chart::Ruled(r) => return r.rolled(q, near),
        })
    }

    /// The flat direction of `way`, a direction of space, at the parameters
    /// `uv` of the `surface`; not of unit length.
    pub fn toward(&self, surface: &Surface, uv: DVec2, way: DVec3) -> DVec2 {
        // Growing `u` and growing `v`, square to each other on all of these.
        let along = || {
            let d = surface.d1(uv).map(|d| d.normalize_or_zero().dot(way));
            DVec2::new(d[0], d[1])
        };
        match self {
            Chart::Cone { sin, up, .. } => {
                DVec2::from_angle(if *up { -uv.x * sin } else { uv.x * sin }).rotate(along())
            }
            Chart::Flat { x, y, .. } => DVec2::new(x.dot(way), y.dot(way)),
            Chart::Ruled(r) => r.toward(uv, way),
            _ => along(),
        }
    }

    /// Which parameter is counted round the surface.
    pub fn round(&self) -> usize {
        match self {
            Chart::Ruled(r) => r.round().map_or(0, |r| r.0),
            _ => 0,
        }
    }

    /// The angle `u` nearest to `near` that means the same place.
    pub fn nearest(&self, u: f64, near: f64) -> f64 {
        match self {
            Chart::Cylinder { .. } | Chart::Cone { .. } => nearest_periodic(u, near, TAU),
            Chart::Profile(p) => match p.curve.period() {
                Some(period) => nearest_periodic(u, near, period),
                None => u,
            },
            Chart::Ruled(r) => match r.round() {
                Some((_, period)) => nearest_periodic(u, near, period),
                None => u,
            },
            Chart::Plane | Chart::Flat { .. } => u,
        }
    }

    /// The knots of the surface in direction `dir` strictly between the
    /// parameters `u0` and `u1`, on every turn of a closed one.
    pub fn knots_between(&self, dir: usize, u0: f64, u1: f64) -> Vec<f64> {
        let (knots, period) = match self {
            Chart::Profile(p) if dir == 0 => {
                (p.knots.iter().map(|k| k.0).collect(), p.curve.period())
            }
            Chart::Ruled(r) => r.knots(dir),
            _ => (Vec::new(), None),
        };
        let (Some(&a), Some(&b)) = (knots.first(), knots.last()) else {
            return Vec::new();
        };
        let turn = |u: f64| ((u - a) / (b - a)).floor() as i64;
        let turns = match period {
            Some(_) => turn(u0.min(u1))..=turn(u0.max(u1)),
            None => 0..=0,
        };
        turns
            .flat_map(|n| knots.iter().map(move |k| k + n as f64 * (b - a)))
            .filter(|k| (k - u0) * (k - u1) < 0.0)
            .collect()
    }
}
