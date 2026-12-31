// SPDX-License-Identifier: AGPL-3.0-or-later
//! The cylinder a ball leaves along a straight way and the torus it leaves
//! round an axis: a circular fillet takes these instead of the fitted
//! surface, so that later tools find the surface they know; likewise the
//! plane, the cone and the cylinder a chamfer's straight line leaves
//! (docs/design/fillet-options.md §2).

use super::super::general::Section;
use super::super::profile::SectionShape;
use super::ribbon::{radius_of, Ribbon};
use crate::bspline::BsplineCurve;
use crate::curve::{nearest_periodic, Circle, Curve, Line};
use crate::geom::{Frame, Plane};
use crate::surface::{Cone, Cylinder, Surface, Torus};
use crate::tol;
use glam::DVec3;

/// How near the sections must lie to the closed form.
const NEAR: f64 = tol::PARAM;

/// The closed form of a ribbon and of its rows.
pub(super) struct Exact {
    pub surface: Surface,
    rows: [Curve; 2],
    /// The fitted rows, whose parameters the caller has.
    fitted: [BsplineCurve; 2],
}

impl Exact {
    /// The curve of the row of `side` with the range of the fitted row's
    /// parameters `u`.
    pub fn row(&self, side: usize, u: [f64; 2]) -> (Curve, [f64; 2]) {
        let (curve, fitted) = (&self.rows[side], &self.fitted[side]);
        let [a, b] = fitted.domain();
        let t = u.map(|u| {
            let t = curve.project(fitted.eval(u));
            match curve.period() {
                Some(p) => {
                    // The way along the fitted row says which turn.
                    let span = if fitted.is_periodic() {
                        p
                    } else {
                        curve.project(fitted.eval(b))
                    };
                    nearest_periodic(t, span * (u - a) / (b - a), p)
                }
                None => t,
            }
        });
        (curve.clone(), t)
    }
}

/// The centre of the ball of a circular section.
pub(super) fn centre(sec: &Section) -> DVec3 {
    let m = 0.5 * (sec.pts[0] + sec.pts[2]);
    let up = (sec.pts[1] - m).normalize_or_zero();
    let half = 0.5 * sec.pts[0].distance(sec.pts[2]);
    m - up * (half * half / sec.pts[1].distance(m))
}

/// The closed form of a circular ribbon, if it has one.
pub(super) fn recognised(r: &Ribbon) -> Option<Exact> {
    let secs: Vec<&Section> = r.skin.profiles.iter().map(|p| &p.sec).collect();
    if r.shape == SectionShape::Flat {
        let (surface, rows) = straight(&secs, None).or_else(|| turned(&secs, None, r))?;
        return Some(Exact {
            surface,
            rows,
            fitted: r.skin.rows.clone(),
        });
    }
    if r.shape != SectionShape::Circular {
        return None;
    }
    let radius = radius_of(secs[0]);
    if secs.iter().any(|s| (radius_of(s) - radius).abs() > NEAR) {
        return None;
    }
    let (surface, rows) =
        straight(&secs, Some(radius)).or_else(|| turned(&secs, Some(radius), r))?;
    Some(Exact {
        surface,
        rows,
        fitted: r.skin.rows.clone(),
    })
}

/// The middle a section is followed by: its ball's centre, or without a
/// ball (`None`, a chamfer) the middle of its line.
fn middle(sec: &Section, radius: Option<f64>) -> DVec3 {
    match radius {
        Some(_) => centre(sec),
        None => 0.5 * (sec.pts[0] + sec.pts[2]),
    }
}

/// A cylinder (a chamfer's plane): every section is the first one moved
/// along one line.
fn straight(secs: &[&Section], radius: Option<f64>) -> Option<(Surface, [Curve; 2])> {
    let centre = |s: &Section| middle(s, radius);
    let (first, last) = (secs[0], secs[secs.len() - 1]);
    let c = centre(first);
    let z = (centre(last) - c).try_normalize()?;
    let moved = |s: &&Section| {
        let by = z * (centre(s) - c).dot(z);
        (0..3).all(|k| (first.pts[k] + by).distance(s.pts[k]) <= NEAR)
    };
    if !secs.iter().all(moved) || (first.pts[0] - c).dot(z).abs() > NEAR {
        return None;
    }
    let x = (first.pts[0] - c).reject_from_normalized(z).normalize();
    let frame = Frame {
        origin: c,
        x,
        y: z.cross(x),
        z,
    };
    let rows = [0, 2].map(|k| {
        Curve::Line(Line {
            origin: first.pts[k],
            dir: z,
        })
    });
    let surface = match radius {
        Some(radius) => Surface::Cylinder(Cylinder { frame, radius }),
        None => Surface::Plane(Plane {
            origin: c,
            x: z,
            y: x,
        }),
    };
    Some((surface, rows))
}

/// A torus (a chamfer's cone): every section is the first one turned about
/// one axis.
fn turned(secs: &[&Section], radius: Option<f64>, r: &Ribbon) -> Option<(Surface, [Curve; 2])> {
    let centre = |s: &Section| middle(s, radius);
    // The axis from three centres (or contacts) well apart.
    let n = secs.len();
    let c = [0, n / 3, 2 * n / 3].map(|i| centre(secs[i]));
    let (u, v) = (c[1] - c[0], c[2] - c[0]);
    let z = u.cross(v).try_normalize()?;
    let w = u.cross(v);
    let o = c[0]
        + (w.cross(u) * v.length_squared() + v.cross(w) * u.length_squared())
            / (2.0 * w.length_squared());
    let major = o.distance(c[0]);
    let size = radius.unwrap_or(secs[0].reach);
    if major <= radius.unwrap_or(0.0) + tol::LINEAR || major > 1e4 * size {
        return None;
    }
    // Along the rows about the axis.
    let on = r.skin.rows[0].domain()[0];
    let way = r.skin.rows[0].d1(on);
    let x = (c[0] - o) / major;
    let z = if z.cross(x).dot(way) < 0.0 { -z } else { z };
    let place = |p: DVec3| {
        let d = p - o;
        let h = d.dot(z);
        ((d - z * h).length(), h)
    };
    let same = |s: &&Section| {
        let mid = (centre(s) - o) / major;
        (0..3).all(|k| {
            let ((r0, h0), (r1, h1)) = (place(secs[0].pts[k]), place(s.pts[k]));
            let d = s.pts[k] - o;
            (r0 - r1).abs() <= NEAR && (h0 - h1).abs() <= NEAR && d.dot(z.cross(mid)).abs() <= NEAR
        }) && place(centre(s)).1.abs() <= NEAR
    };
    if !secs.iter().all(same) {
        return None;
    }
    let y = z.cross(x);
    let frame = Frame { origin: o, x, y, z };
    let rows = [0, 2].map(|k| {
        let (radius, h) = place(secs[0].pts[k]);
        Curve::Circle(Circle {
            center: o + z * h,
            x,
            y,
            radius,
        })
    });
    let surface = match radius {
        Some(minor) => Surface::Torus(Torus {
            frame,
            major,
            minor,
        }),
        None => {
            let ((r0, h0), (r1, h1)) = (place(secs[0].pts[0]), place(secs[0].pts[2]));
            let frame = Frame {
                origin: o + z * h0,
                ..frame
            };
            if (r0 - r1).abs() <= NEAR {
                Surface::Cylinder(Cylinder { frame, radius: r0 })
            } else if (h0 - h1).abs() <= NEAR {
                Surface::Plane(Plane {
                    origin: frame.origin,
                    x,
                    y,
                })
            } else {
                Surface::Cone(Cone {
                    frame,
                    radius: r0,
                    half_angle: ((r1 - r0) / (h1 - h0)).atan(),
                })
            }
        }
    };
    Some((surface, rows))
}
