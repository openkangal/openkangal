// SPDX-License-Identifier: AGPL-3.0-or-later
//! A panel bulged by a given height while its border keeps place, tangent and
//! bend (docs/design/ducts-and-edits.md §9): over the shares `s` and `t` of the
//! way across the skin a point moves by `64 s³(1-s)³ · 64 t³(1-t)³` of the
//! height.

use super::local;
use super::DeformError;
use crate::brep::{Edge, Face, Solid};
use crate::bspline::BsplineSurface;
use crate::check::check_body;
use crate::curve::Curve;
use crate::geom::Plane;
use crate::surface::Surface;
use crate::tol;
use crate::uv::{edge_samples, loop_uv};
use glam::{DVec2, DVec3};
use std::fmt;
use std::sync::Arc;

/// Of the weight, in each direction.
const DEGREE: usize = 6;
/// Samples of an edge where the parameters of the face are looked for.
const SEGMENTS: usize = 48;
/// Steps the made skin is looked at in, each way.
const LOOKS: usize = 24;
/// An edge that moves less than this keeps its curve, mm.
const STILL: f64 = 1e-9;

#[derive(Clone, Debug)]
pub struct Bulged {
    pub body: Solid,
    /// How far the skin lies off the exact shape at most, mm; 0 without a fit.
    pub off: f64,
    /// The face is a part of its skin only: its own border moves where it lies
    /// inside, the border of the skin beneath stays.
    pub trimmed: bool,
}

/// Why a skin cannot be bulged.
#[derive(Clone, Debug, PartialEq)]
pub enum BulgeError {
    /// It has several faces, or none.
    Faces,
    /// It goes round: there is no border to keep in one direction.
    Round,
    Deform(DeformError),
}

impl From<DeformError> for BulgeError {
    fn from(e: DeformError) -> BulgeError {
        BulgeError::Deform(e)
    }
}

impl fmt::Display for BulgeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BulgeError::Faces => write!(f, "the skin is not one face"),
            BulgeError::Round => write!(f, "the skin goes round and has no border there"),
            BulgeError::Deform(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for BulgeError {}

/// `64 s³(1-s)³`: 1 in the middle, 0 at both ends with two slopes.
fn hump(s: f64) -> f64 {
    let s = s.clamp(0.0, 1.0);
    (4.0 * s * (1.0 - s)).powi(3)
}

/// The rectangle of parameters whose border stays.
#[derive(Clone, Copy, Debug)]
struct Patch {
    lo: DVec2,
    hi: DVec2,
}

impl Patch {
    fn weight(&self, uv: DVec2) -> f64 {
        let s = (uv - self.lo) / (self.hi - self.lo);
        hump(s.x) * hump(s.y)
    }

    /// `uv` on the turn of a round surface the rectangle lies on.
    fn near(&self, mut uv: DVec2, surface: &Surface) -> DVec2 {
        let (whole, middle) = (surface.domain(), 0.5 * (self.lo + self.hi));
        for (d, period) in [whole.u_period, whole.v_period].into_iter().enumerate() {
            if let Some(p) = period {
                uv[d] += p * ((middle[d] - uv[d]) / p).round();
            }
        }
        uv
    }

    fn at(&self, i: usize, j: usize, n: usize) -> DVec2 {
        self.lo + (self.hi - self.lo) * DVec2::new(i as f64, j as f64) / n as f64
    }
}

/// The one face of `body` bulged by `height` along `way`, without one along the
/// normal in the middle of its skin.
pub fn bulged(body: &Solid, way: Option<DVec3>, height: f64) -> Result<Bulged, BulgeError> {
    let [face] = &body.faces[..] else {
        return Err(BulgeError::Faces);
    };
    if !height.is_finite() || height.abs() <= tol::LINEAR {
        return Err(DeformError::BadValue.into());
    }
    let surface = beneath(body, face);
    let (patch, trimmed) = patch(body, face, &surface)?;
    let middle = surface.normal(0.5 * (patch.lo + patch.hi));
    let middle = if face.reversed { -middle } else { middle };
    let way = way.unwrap_or(middle).try_normalize();
    let vector = way.ok_or(DeformError::BadValue)? * height;

    let map = |uv: DVec2| surface.eval(uv) + vector * patch.weight(uv);
    let (made, fitted) = match without_weights(&surface, &patch) {
        Some(s) => (raised_by(&s, &patch, vector)?, false),
        None => {
            // A sum with weights has no such form of low degree: it is followed.
            let at = [0, 1].map(|d| {
                let (a, b) = (patch.lo[d], patch.hi[d]);
                (0..=8).map(|k| a + (b - a) * f64::from(k) / 8.0).collect()
            });
            (local::surface_by(&map, at, [false; 2])?, true)
        }
    };
    let mut off: f64 = 0.0;
    for i in 0..=LOOKS {
        for j in 0..=LOOKS {
            let uv = patch.at(i, j, LOOKS);
            off = off.max(made.eval(uv).distance(map(uv)));
            // A push along the skin may lay it over itself.
            if made.normal(uv).dot(surface.normal(uv)) < 0.0 {
                return Err(DeformError::Folds.into());
            }
        }
    }

    let mut out = body.clone();
    let moved = |p: DVec3| p + vector * patch.weight(patch.near(surface.project(p), &surface));
    for v in &mut out.vertices {
        *v = moved(*v);
    }
    for e in &mut out.edges {
        let still = (0..=SEGMENTS).all(|k| {
            let p = e.eval(e.t0 + (e.t1 - e.t0) * k as f64 / SEGMENTS as f64);
            moved(p).distance(p) <= STILL
        });
        if !still {
            let curve = Curve::Bspline(Arc::new(local::edge(e, &moved)?));
            *e = Edge { curve, ..e.clone() };
        }
    }
    out.faces[0].surface = Surface::Bspline(Arc::new(made));
    check_body(&out).map_err(DeformError::InvalidResult)?;
    Ok(Bulged {
        body: out,
        off: if fitted { off } else { 0.0 },
        trimmed,
    })
}

/// The surface of `face`; a plane is turned so that its x runs along the longest
/// straight edge, for a plane has no directions of its own.
fn beneath(body: &Solid, face: &Face) -> Surface {
    let Surface::Plane(plane) = &face.surface else {
        return face.surface.clone();
    };
    let mut best = DVec3::ZERO;
    for e in &body.edges {
        let along = e.eval(e.t1) - e.eval(e.t0);
        if matches!(e.curve, Curve::Line(_)) && along.length() > best.length() + tol::LINEAR {
            best = along;
        }
    }
    let x = best.try_normalize().unwrap_or(plane.x);
    let y = plane.x.cross(plane.y).cross(x);
    let origin = plane.origin;
    Surface::Plane(Plane { origin, x, y })
}

/// Whose border stays: the whole of a surface that ends, otherwise the rectangle
/// round the face. With it whether the face is only a part of that.
fn patch(body: &Solid, face: &Face, surface: &Surface) -> Result<(Patch, bool), BulgeError> {
    let turned = Face {
        surface: surface.clone(),
        ..face.clone()
    };
    let samples = edge_samples(body, SEGMENTS);
    let (mut lo, mut hi) = (DVec2::INFINITY, DVec2::NEG_INFINITY);
    let mut border = Vec::new();
    for lp in &face.loops {
        let uv = loop_uv(&turned, lp, &samples).map_err(|_| DeformError::Face { face: 0 })?;
        for q in uv {
            lo = lo.min(q.uv);
            hi = hi.max(q.uv);
            border.push(q.uv);
        }
    }
    let whole = surface.domain();
    let ends = [(whole.u, whole.u_period), (whole.v, whole.v_period)];
    for (d, (range, period)) in ends.into_iter().enumerate() {
        match period {
            Some(p) if hi[d] - lo[d] >= p * (1.0 - 1e-6) => return Err(BulgeError::Round),
            None if matches!(surface, Surface::Bspline(_)) => [lo[d], hi[d]] = range,
            _ => {}
        }
    }
    let size = hi - lo;
    if !(size.min_element() > tol::PARAM) {
        return Err(DeformError::Face { face: 0 }.into());
    }
    let inside = |q: &DVec2| {
        let s = (*q - lo) / size;
        s.min(DVec2::ONE - s).min_element() > 1e-6
    };
    Ok((Patch { lo, hi }, border.iter().any(inside)))
}

/// `surface` over `patch` as a B-spline without weights that is clamped at its
/// border; `None` when it has none.
fn without_weights(surface: &Surface, patch: &Patch) -> Option<BsplineSurface> {
    let ranges = [0, 1].map(|d| [patch.lo[d], patch.hi[d]]);
    let made = match surface {
        Surface::Extrusion(x) => x.to_bspline(ranges[1])?.sub_patch(ranges[0], ranges[1]),
        Surface::Plane(_) | Surface::Bspline(_) => {
            BsplineSurface::from_surface(surface, ranges[0], ranges[1]).map(|p| p.surface)
        }
        _ => return None,
    };
    // Of a periodic surface the piece may lie a turn away: that is followed too.
    let same = |s: &BsplineSurface| {
        let own = s.domain();
        (0..2).all(|d| (0..2).all(|k| (own[d][k] - ranges[d][k]).abs() <= tol::PARAM))
    };
    made.ok().filter(|s| !s.is_rational() && same(s))
}

/// `s` with `vector` times the weight added to its control points: exact. Only
/// the sum is needed, no product, so a degree of 6 does; a lower one is raised.
fn raised_by(
    s: &BsplineSurface,
    patch: &Patch,
    vector: DVec3,
) -> Result<BsplineSurface, DeformError> {
    let bad = |_| DeformError::BadValue;
    let mut s = s.clone();
    for d in 0..2 {
        let more = DEGREE.saturating_sub(s.degree()[d]);
        s = s.elevate(d, more).map_err(bad)?;
    }
    let (degree, count) = (s.degree(), s.count());
    let of =
        [0, 1].map(|d| points_of_hump(degree[d], s.knots(d), count[d], patch.lo[d], patch.hi[d]));
    let mut points = s.points().to_vec();
    for (k, p) in points.iter_mut().enumerate() {
        *p += vector * of[0][k / count[1]] * of[1][k % count[1]];
    }
    let knots = [s.knots(0).to_vec(), s.knots(1).to_vec()];
    BsplineSurface::new(degree, knots, count, points, None).map_err(bad)
}

/// The control values of [`hump`] over `[a, b]` in a clamped space of B-splines
/// of degree 6 or more: its polar form at the `degree` knots of each,
/// `64 (e₃/C₃ - 3 e₄/C₄ + 3 e₅/C₅ - e₆/C₆)` with the elementary symmetric sums
/// `eₖ` of the knots and `Cₖ` their numbers of terms.
fn points_of_hump(degree: usize, knots: &[f64], count: usize, a: f64, b: f64) -> Vec<f64> {
    let value = |i: usize| {
        let own = &knots[i + 1..=i + degree];
        let mut shares: Vec<f64> = own.iter().map(|t| (t - a) / (b - a)).collect();
        // From the nearer end: the first three are then exactly 0 at both.
        if shares.iter().sum::<f64>() > 0.5 * degree as f64 {
            shares.iter_mut().for_each(|s| *s = 1.0 - *s);
        }
        let mut e = [0.0; DEGREE + 1];
        e[0] = 1.0;
        for s in shares {
            for k in (1..=DEGREE).rev() {
                e[k] += s * e[k - 1];
            }
        }
        let mut terms = 1.0;
        for (k, e) in e.iter_mut().enumerate().skip(1) {
            terms *= (degree + 1 - k) as f64 / k as f64;
            *e /= terms;
        }
        64.0 * (e[3] - 3.0 * e[4] + 3.0 * e[5] - e[6])
    };
    (0..count).map(value).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::body::surface_patch;
    use crate::geom::Frame;
    use crate::surface::Cylinder;

    fn square() -> Solid {
        let plane = Surface::Plane(Plane {
            origin: DVec3::ZERO,
            x: DVec3::X,
            y: DVec3::Y,
        });
        surface_patch(&plane, [0.0, 100.0], [0.0, 100.0]).unwrap()
    }

    /// The volume below is `5 (100 · 64/140)²`.
    #[test]
    fn a_square_bulges_by_the_height_over_the_known_volume() {
        let made = bulged(&square(), None, 5.0).unwrap();
        assert!(!made.trimmed);
        assert_eq!(made.off, 0.0);
        let Surface::Bspline(s) = &made.body.faces[0].surface else {
            panic!("a B-spline")
        };
        let place = |x: f64, y: f64| s.eval(s_uv(s, x, y));
        assert!((place(0.5, 0.5).z - 5.0).abs() < 1e-12);
        // Every step of a sum over a grid, which is exact to its last digits:
        // the weight and its first slopes are 0 at both ends.
        let n = 200;
        let mut volume = 0.0;
        for i in 0..n {
            for j in 0..n {
                let p = place(f64::from(i) / f64::from(n), f64::from(j) / f64::from(n));
                volume += p.z * (100.0 / f64::from(n)).powi(2);
            }
        }
        assert!((volume - 10_448.979_6).abs() < 0.01, "{volume}");
        // Place, slope and bend of the border.
        for k in 0..=10 {
            let t = f64::from(k) / 10.0;
            for (x, y) in [(0.0, t), (1.0, t), (t, 0.0), (t, 1.0)] {
                let d = s.ders2(s_uv(s, x, y));
                assert!(d.iter().all(|d| d.z.abs() < 1e-12), "{x} {y}");
            }
        }
    }

    fn s_uv(s: &BsplineSurface, x: f64, y: f64) -> DVec2 {
        let [u, v] = s.domain();
        DVec2::new(u[0] + x * (u[1] - u[0]), v[0] + y * (v[1] - v[0]))
    }

    /// A quarter of a tube has weights: fitted, and told how far off.
    #[test]
    fn a_skin_with_weights_is_followed_closely() {
        let tube = Surface::Cylinder(Cylinder {
            frame: Frame::WORLD,
            radius: 40.0,
        });
        let quarter = surface_patch(&tube, [0.0, 1.5], [0.0, 60.0]).unwrap();
        let made = bulged(&quarter, None, 3.0).unwrap();
        assert!(made.off > 0.0 && made.off < 1e-6, "{}", made.off);
        let middle = DVec2::new(0.75, 30.0);
        let p = made.body.faces[0].surface.eval(middle);
        assert!((p.truncate().length() - 43.0).abs() < 1e-6, "{p}");
        let round = surface_patch(&tube, [0.0, std::f64::consts::TAU], [0.0, 60.0]).unwrap();
        assert_eq!(bulged(&round, None, 3.0).unwrap_err(), BulgeError::Round);
    }
}
