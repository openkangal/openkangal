// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the side of a surface can be made to meet
//! (docs/design/match-and-fill.md): the side of another one, a curve anywhere on
//! a face, or, half the way from both, the side of another surface that moves
//! as well.

use super::match_sides::{match_sides, Give, MatchedSides, SideGoal};
use super::match_surface::to_umax;
use super::shape::{ShapeError, Side};
use super::surf::BsplineSurface;
use crate::surface::Surface;
use glam::{DVec2, DVec3};

/// A side of a B-spline surface, or a stretch of it.
pub struct BoundaryRim {
    /// Turned so that the side is where u ends.
    surface: BsplineSurface,
    /// v at the shares 0 and 1.
    ends: [f64; 2],
}

impl BoundaryRim {
    /// The side `side` of `target`, whole or between the places nearest `on`,
    /// run so that it begins nearer `start` than `end`.
    pub fn new(
        target: &BsplineSurface,
        side: Side,
        on: Option<[DVec3; 2]>,
        [start, end]: [DVec3; 2],
    ) -> Result<BoundaryRim, ShapeError> {
        if target.periodic().iter().any(|p| *p) {
            return Err(ShapeError::Periodic);
        }
        let surface = to_umax(target, side);
        let [u, v] = surface.domain();
        let mut ends = v;
        if let Some(on) = on {
            let edge = surface.iso(0, u[1])?;
            let [a, b] = on.map(|p| edge.closest(p).0);
            ends = [a.min(b), a.max(b)];
            if !(ends[1] - ends[0] > 1e-9 * (v[1] - v[0])) {
                return Err(ShapeError::DegenerateTarget);
            }
        }
        let at = |v: f64| surface.eval(DVec2::new(u[1], v));
        let [a, b] = ends.map(at);
        if start.distance(b) + end.distance(a) < start.distance(a) + end.distance(b) {
            ends.reverse();
        }
        Ok(BoundaryRim { surface, ends })
    }

    pub fn at(&self, t: f64) -> Option<[DVec3; 3]> {
        let [a, b] = self.ends;
        let u = self.surface.domain()[0][1];
        let d = self.surface.ders2(DVec2::new(u, a + (b - a) * t));
        Some([d[0], d[1], d[3]])
    }

    /// The shares at which the side has a knot.
    pub fn breaks(&self) -> Vec<f64> {
        let [a, b] = self.ends;
        let all = self.surface.breaks(1).into_iter();
        let mut out: Vec<f64> = (all.map(|v| (v - a) / (b - a)))
            .filter(|t| *t > 0.0 && *t < 1.0)
            .collect();
        out.sort_by(f64::total_cmp);
        out
    }

    pub fn degree(&self) -> usize {
        self.surface.degree()[1]
    }
}

/// Steps along a curve on a face.
const H: f64 = 1e-4;

/// A curve laid onto a face, and the face beside it.
pub struct FaceRim<'a> {
    surface: &'a Surface,
    curve: &'a dyn Fn(f64) -> DVec3,
    /// On which side of the curve the matched surface lies.
    turn: f64,
}

/// `(x, y)` with `m = x p + y q`, `m` in the plane of both.
fn in_plane(m: DVec3, p: DVec3, q: DVec3) -> Option<(f64, f64)> {
    let c = p.cross(q);
    let square = c.length_squared();
    (square > 0.0).then(|| (m.cross(q).dot(c) / square, p.cross(m).dot(c) / square))
}

impl<'a> FaceRim<'a> {
    /// `curve` over the shares 0 to 1, laid onto `surface` by the nearest
    /// places. `toward`: where the matched surface goes from the middle of it.
    pub fn new(
        surface: &'a Surface,
        curve: &'a dyn Fn(f64) -> DVec3,
        toward: DVec3,
    ) -> Option<FaceRim<'a>> {
        let mut rim = FaceRim {
            surface,
            curve,
            turn: 1.0,
        };
        let [_, across, _] = rim.at(0.5)?;
        if across.dot(toward) < 0.0 {
            rim.turn = -1.0;
        }
        Some(rim)
    }

    fn foot(&self, t: f64) -> (DVec2, DVec3) {
        let uv = self.surface.project((self.curve)(t));
        (uv, self.surface.eval(uv))
    }

    pub fn at(&self, t: f64) -> Option<[DVec3; 3]> {
        let (uv, p) = self.foot(t);
        let (a, b) = ((t - H).max(0.0), (t + H).min(1.0));
        let way = self.foot(b).1 - self.foot(a).1;
        let [fp, fq] = self.surface.d1(uv);
        let n = fp.cross(fq).try_normalize()?;
        let m = n.cross(way).try_normalize()? * self.turn;
        let (x, y) = in_plane(m, fp, fq)?;
        let [pp, pq, qq] = self.surface.d2(uv);
        let bend = (pp * (x * x) + pq * (2.0 * x * y) + qq * (y * y)).dot(n);
        Some([p, m, n * bend])
    }
}

/// A side as both sides of a joint see it.
struct Beside<'a> {
    surface: &'a BsplineSurface,
    side: Side,
}

impl Beside<'_> {
    /// Parameters at the share `t`.
    fn uv(&self, t: f64) -> DVec2 {
        let [[a, b], [c, d]] = self.surface.domain();
        let (u, v) = (a + (b - a) * t, c + (d - c) * t);
        match self.side {
            Side::UMin => DVec2::new(a, v),
            Side::UMax => DVec2::new(b, v),
            Side::VMin => DVec2::new(u, c),
            Side::VMax => DVec2::new(u, d),
        }
    }

    /// The share of the place nearest `p`.
    fn share(&self, p: DVec3) -> Option<f64> {
        let [[a, b], [c, d]] = self.surface.domain();
        let (dir, at) = match self.side {
            Side::UMin => (0, a),
            Side::UMax => (0, b),
            Side::VMin => (1, c),
            Side::VMax => (1, d),
        };
        let edge = self.surface.iso(dir, at).ok()?;
        let [lo, hi] = edge.domain();
        Some((edge.closest(p).0 - lo) / (hi - lo))
    }

    /// Place, way along, normal and way into the surface at the share `t`.
    fn frame(&self, t: f64) -> Option<[DVec3; 4]> {
        let [p, u, v] = self.surface.ders(self.uv(t));
        let n = u.cross(v).try_normalize()?;
        let (along, into) = match self.side {
            Side::UMin => (v, u),
            Side::UMax => (v, -u),
            Side::VMin => (u, v),
            Side::VMax => (u, -v),
        };
        Some([p, along, n, into])
    }

    /// The bend along the tangent direction `m`, seen along `n`.
    fn bend(&self, t: f64, m: DVec3, n: DVec3) -> Option<f64> {
        let d = self.surface.ders2(self.uv(t));
        let own = d[1].cross(d[2]).try_normalize()?;
        let (x, y) = in_plane(m, d[1], d[2])?;
        let all = d[3] * (x * x) + d[4] * (2.0 * x * y) + d[5] * (y * y);
        Some(all.dot(own) * own.dot(n).signum())
    }
}

/// What both of two sides meet half the way from `own` to `other`.
fn middle(own: &Beside, other: &Beside, t: f64) -> Option<[DVec3; 3]> {
    let [p, along, n1, into] = own.frame(t)?;
    let s = other.share(p)?;
    let [q, their, n2, back] = other.frame(s)?;
    let n2 = if n1.dot(n2) < 0.0 { -n2 } else { n2 };
    let n = (n1 + n2).try_normalize()?;
    let their = if along.dot(their) < 0.0 {
        -their
    } else {
        their
    };
    let way = along.normalize_or_zero() + their.normalize_or_zero();
    let way = (way - n * way.dot(n)).try_normalize()?;
    let turned = |v: DVec3| {
        let m = n.cross(way);
        if m.dot(v) < 0.0 {
            -m
        } else {
            m
        }
    };
    // Each bend is read in its own tangent plane.
    let flat = |v: DVec3, n: DVec3| (v - n * v.dot(n)).normalize_or_zero();
    let k1 = own.bend(t, flat(turned(into), n1), n)?;
    let k2 = other.bend(s, flat(turned(back), n2), n)?;
    Some([0.5 * (p + q), turned(into), n * (0.5 * (k1 + k2))])
}

/// Both surfaces changed to meet each other half the way, order 0 to 2. Which
/// one is named first makes no difference. A normal missing at the edge is
/// refused, and so is a surface folded back on its neighbour.
pub fn half_way(
    a: (&BsplineSurface, Side),
    b: (&BsplineSurface, Side),
    order: usize,
    give: Give,
) -> Result<[MatchedSides; 2], ShapeError> {
    let sides = [a, b].map(|(surface, side)| Beside { surface, side });
    for k in 0..=16 {
        let t = k as f64 / 16.0;
        let goes_on = || -> Option<bool> {
            let [p, _, n1, into] = sides[0].frame(t)?;
            let [_, _, n2, back] = sides[1].frame(sides[1].share(p)?)?;
            // Into one is out of the other.
            Some(n1.dot(n2).abs() > 1e-6 && into.dot(back) < 0.0)
        };
        if !goes_on().ok_or(ShapeError::UndefinedNormal { at: t })? {
            return Err(ShapeError::DegenerateTarget);
        }
    }
    let one = |i: usize| {
        let (own, other) = (&sides[i], &sides[1 - i]);
        let rim = |t: f64| middle(own, other, t);
        let goal = SideGoal {
            side: own.side,
            order,
            tension: 1.0,
            rim: &rim,
            breaks: Vec::new(),
            degree: 3,
        };
        match_sides(own.surface, &[goal], give)
    };
    Ok([one(0)?, one(1)?])
}

#[cfg(test)]
#[path = "rims_tests.rs"]
mod tests;
