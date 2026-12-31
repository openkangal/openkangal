// SPDX-License-Identifier: AGPL-3.0-or-later
//! Closest points between two measured elements (docs/design/measure.md).
//!
//! The minimum distance between two bounded elements is attained either
//! where both closest points are interior (a critical pair: the joining
//! segment is normal to both) or on a boundary (a curve end, a face's edge).
//! [`closest`] collects candidates of every kind and keeps the nearest:
//!
//! - point / curve: the projection onto the curve within its range;
//! - point / face: the critical points of the distance on the surface
//!   ([`surface_candidates`], closed forms) that lie in the face, and the
//!   projections onto its edges;
//! - curve / curve: the kernel's [`min_distance`] (closed form for two
//!   lines);
//! - curve / face: the curve's ends, the face's edges, the curve's crossings
//!   of the surface inside the face (distance 0), and the local minima of the
//!   distance along the curve (sampled, then polished by golden section);
//! - face / face: every edge of one against the other face, crossings of the
//!   two surfaces inside both faces (distance 0), and alternating projections
//!   from points spread over each face (interior critical pairs).
//!
//! A result is `exact` when it was computed on analytic geometry and every
//! iteration converged to rounding level; an intersection curve (a marched
//! edge) or an iteration that did not converge makes it numeric.

use crate::boolean::chart::{FaceChart, Where};
use crate::brep::{FaceId, Solid};
use crate::curve::Curve;
use crate::geom::Plane;
use crate::intersect::{curve_surface_in, surface_surface, Aabb, IsectGeom};
use crate::surface::Surface;
use crate::triangle::segment_segment;
use glam::{DVec2, DVec3};
use std::f64::consts::TAU;

/// Something to measure from or to.
#[derive(Clone, Debug)]
pub enum Target<'a> {
    Point(DVec3),
    /// A bounded curve: an edge, a sketch line or arc.
    Curve {
        curve: Curve,
        range: [f64; 2],
    },
    /// A face of a solid.
    Face {
        solid: &'a Solid,
        face: FaceId,
    },
    /// An unbounded plane (a plane feature).
    Plane(Plane),
}

/// The closest points of two elements.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Closest {
    pub distance: f64,
    /// The closest point on the first element.
    pub a: DVec3,
    /// The closest point on the second element.
    pub b: DVec3,
    pub exact: bool,
}

/// Points of `s` where the distance to `p` is critical (every local minimum
/// is among them), in closed form. Where the minima form a circle (a point
/// on the axis of a surface of revolution, the centre of a sphere) the
/// circle is sampled.
pub fn surface_candidates(s: &Surface, p: DVec3) -> Vec<DVec3> {
    const RING: usize = 32;
    let ring = |f: &dyn Fn(f64) -> DVec3| -> Vec<DVec3> {
        (0..RING).map(|k| f(TAU * k as f64 / RING as f64)).collect()
    };
    match s {
        Surface::Plane(pl) => {
            let n = pl.normal();
            vec![p - n * n.dot(p - pl.origin)]
        }
        Surface::Cylinder(c) => {
            let f = &c.frame;
            let l = f.to_local(p);
            let rho = l.x.hypot(l.y);
            if rho <= 1e-12 * c.radius.max(1.0) {
                return ring(&|u| {
                    f.to_world(DVec3::new(c.radius * u.cos(), c.radius * u.sin(), l.z))
                });
            }
            let e = DVec3::new(l.x / rho, l.y / rho, 0.0);
            [1.0, -1.0]
                .iter()
                .map(|s| f.to_world(e * (s * c.radius) + DVec3::Z * l.z))
                .collect()
        }
        Surface::Cone(c) => {
            let f = &c.frame;
            let l = f.to_local(p);
            let rho = l.x.hypot(l.y);
            let tan = c.half_angle.tan();
            let apex_v = c.apex_v();
            let on_generator = |e: DVec3, signed_rho: f64| -> DVec3 {
                let mut v = (l.z + tan * (signed_rho - c.radius)) / (1.0 + tan * tan);
                if c.radius_at(v) < 0.0 {
                    v = apex_v;
                }
                f.to_world(e * c.radius_at(v).max(0.0) + DVec3::Z * v)
            };
            let mut out = vec![c.apex()];
            if rho <= 1e-12 * c.radius.max(1.0) {
                // On the axis: the closest points form a circle.
                let v = (l.z - tan * c.radius) / (1.0 + tan * tan);
                let v = if c.radius_at(v) < 0.0 { apex_v } else { v };
                let r = c.radius_at(v).max(0.0);
                out.extend(ring(&|u| {
                    f.to_world(DVec3::new(r * u.cos(), r * u.sin(), v))
                }));
                return out;
            }
            let e = DVec3::new(l.x / rho, l.y / rho, 0.0);
            out.push(on_generator(e, rho));
            out.push(on_generator(-e, -rho));
            out
        }
        Surface::Sphere(sp) => {
            let d = p - sp.frame.origin;
            let len = d.length();
            if len <= 1e-12 * sp.radius.max(1.0) {
                let f = &sp.frame;
                let mut out = vec![f.origin + f.z * sp.radius, f.origin - f.z * sp.radius];
                out.extend(ring(&|u| {
                    f.to_world(DVec3::new(u.cos(), u.sin(), 0.0) * sp.radius)
                }));
                return out;
            }
            let n = d / len;
            vec![
                sp.frame.origin + n * sp.radius,
                sp.frame.origin - n * sp.radius,
            ]
        }
        Surface::Torus(t) => {
            let f = &t.frame;
            let l = f.to_local(p);
            let rho = l.x.hypot(l.y);
            let tube = |e: DVec3| -> Vec<DVec3> {
                let centre = e * t.major;
                let w = l - centre;
                let len = w.length();
                if len <= 1e-12 * t.minor.max(1.0) {
                    // At the centre of the tube: the tube circle.
                    return ring(&|v| {
                        f.to_world(centre + (e * v.cos() + DVec3::Z * v.sin()) * t.minor)
                    });
                }
                let n = w / len;
                vec![
                    f.to_world(centre + n * t.minor),
                    f.to_world(centre - n * t.minor),
                ]
            };
            if rho <= 1e-12 * t.major.max(1.0) {
                return (0..RING)
                    .flat_map(|k| {
                        let u = TAU * k as f64 / RING as f64;
                        tube(DVec3::new(u.cos(), u.sin(), 0.0))
                    })
                    .collect();
            }
            let e = DVec3::new(l.x / rho, l.y / rho, 0.0);
            let mut out = tube(e);
            out.extend(tube(-e));
            out
        }
        // The local minima of the plane distance to the curve, at the
        // point's height.
        Surface::Sweep(x) => vec![x.eval(x.project(p))],
        Surface::Bspline(x) => vec![x.eval(x.project(p))],
        Surface::Extrusion(x) => {
            let h = x.height(p);
            x.curve
                .closest_all(x.local(p), f64::INFINITY)
                .into_iter()
                .map(|(t, _)| x.eval(t) + x.frame.z * h)
                .collect()
        }
    }
}

/// An edge of a face, with a box holding it: what is farther than the best
/// distance so far is not measured.
struct Side {
    curve: Curve,
    range: [f64; 2],
    hull: Aabb,
}

impl Side {
    fn new(curve: &Curve, range: [f64; 2]) -> Side {
        Side {
            curve: curve.clone(),
            range,
            hull: curve_hull(curve, range),
        }
    }
}

/// A box holding a curve over its range: the box of points along it grown
/// by twice their largest spacing.
fn curve_hull(c: &Curve, r: [f64; 2]) -> Aabb {
    const N: usize = 16;
    let pts: Vec<DVec3> = (0..=N)
        .map(|k| c.eval(r[0] + (r[1] - r[0]) * k as f64 / N as f64))
        .collect();
    let gap = pts
        .windows(2)
        .map(|w| w[0].distance(w[1]))
        .fold(0.0, f64::max);
    let grow = match c {
        Curve::Line(_) => DVec3::ZERO,
        _ => DVec3::splat(2.0 * gap),
    };
    let (lo, hi) = pts
        .iter()
        .fold((pts[0], pts[0]), |(lo, hi), &p| (lo.min(p), hi.max(p)));
    Aabb::new(lo - grow, hi + grow)
}

/// A box that surely holds a face, from the box `b` of points spread over it:
/// where two faces cross is looked for in it, and between the points a round
/// face stands higher than they do. With the hulls of its edges, and beyond
/// a flat face by a quarter of its size: the points are at most a turn's
/// seventh apart.
fn holding(b: &Aabb, edges: &[Side], surface: &Surface) -> Aabb {
    let grow = match surface {
        Surface::Plane(_) => 0.0,
        _ => 0.25 * b.diagonal(),
    };
    let grow = DVec3::splat(grow);
    let first = Aabb::new(b.min - grow, b.max + grow);
    edges.iter().fold(first, |b, s| {
        Aabb::new(b.min.min(s.hull.min), b.max.max(s.hull.max))
    })
}

/// The distance between two boxes (0 when they meet).
fn box_gap(a: &Aabb, b: &Aabb) -> f64 {
    (b.min - a.max).max(a.min - b.max).max(DVec3::ZERO).length()
}

/// A face (or an unbounded plane) with what the search needs.
struct Patch {
    surface: Surface,
    /// `None` for an unbounded plane.
    chart: Option<FaceChart>,
    edges: Vec<Side>,
    /// Points spread over the face, to start alternating projections from.
    seeds: Vec<DVec3>,
    bounds: Option<Aabb>,
    /// A box known to hold the whole face, when the caller has one.
    hull: Option<Aabb>,
}

impl Patch {
    fn of_face(solid: &Solid, face: FaceId) -> Option<Patch> {
        let f = solid.faces.get(face)?;
        let chart = FaceChart::new(&solid.vertices, &solid.edges, f).ok()?;
        let mut edges: Vec<Side> = Vec::new();
        let mut seeds = Vec::new();
        for ce in f.loops.iter().flatten() {
            let e = &solid.edges[ce.edge];
            if !edges
                .iter()
                .any(|s| s.curve == e.curve && s.range == [e.t0, e.t1])
            {
                edges.push(Side::new(&e.curve, [e.t0, e.t1]));
            }
            seeds.push(solid.vertices[e.start]);
        }
        // A grid of parameter points inside the face.
        const GRID: usize = 7;
        let (lo, hi) = (chart.lo, chart.hi);
        for i in 0..GRID {
            for j in 0..GRID {
                let uv = DVec2::new(
                    lo.x + (hi.x - lo.x) * (i as f64 + 0.5) / GRID as f64,
                    lo.y + (hi.y - lo.y) * (j as f64 + 0.5) / GRID as f64,
                );
                if chart.inside_uv(uv) {
                    seeds.push(f.surface.eval(uv));
                }
            }
        }
        let mut pts: Vec<DVec3> = seeds.clone();
        for Side { curve, range, .. } in &edges {
            let [a, b] = *range;
            pts.extend((0..=16).map(|k| curve.eval(a + (b - a) * k as f64 / 16.0)));
        }
        let bounds = pts.iter().fold(None, |b: Option<Aabb>, &p| {
            Some(match b {
                None => Aabb::new(p, p),
                Some(b) => Aabb::new(b.min.min(p), b.max.max(p)),
            })
        });
        let bounds = bounds.map(|b| holding(&b, &edges, &f.surface));
        Some(Patch {
            surface: f.surface.clone(),
            chart: Some(chart),
            edges,
            seeds,
            bounds,
            hull: None,
        })
    }

    fn of_plane(plane: Plane) -> Patch {
        Patch {
            surface: Surface::Plane(plane),
            chart: None,
            edges: Vec::new(),
            seeds: vec![plane.origin],
            bounds: None,
            hull: None,
        }
    }

    fn inside(&self, p: DVec3) -> bool {
        self.chart
            .as_ref()
            .is_none_or(|c| c.contains(p) != Where::Out)
    }

    fn analytic(&self) -> bool {
        self.edges
            .iter()
            .all(|s| !matches!(s.curve, Curve::Intersection(_)))
    }

    /// The point of the face nearest `p`: interior critical points and the
    /// projections onto the edges.
    fn nearest(&self, p: DVec3) -> Option<(DVec3, f64)> {
        let mut best: Option<(DVec3, f64)> = None;
        for q in surface_candidates(&self.surface, p) {
            let d = q.distance(p);
            // The inside test is what costs: only for a nearer point.
            if best.is_none_or(|b| d < b.1) && self.inside(q) {
                best = Some((q, d));
            }
        }
        for Side { curve, range, hull } in &self.edges {
            // An edge whose box is farther cannot be nearer.
            if best.is_some_and(|b| hull.distance(p) > b.1) {
                continue;
            }
            let q = curve.eval(curve.project_in(p, range[0], range[1]));
            let d = q.distance(p);
            if best.is_none_or(|b| d < b.1) {
                best = Some((q, d));
            }
        }
        best
    }
}

enum Geo {
    Point(DVec3),
    Curve(Curve, [f64; 2]),
    Patch(Box<Patch>),
}

fn geo(t: &Target) -> Option<Geo> {
    Some(match t {
        Target::Point(p) => Geo::Point(*p),
        Target::Curve { curve, range } => Geo::Curve(curve.clone(), *range),
        Target::Face { solid, face } => Geo::Patch(Box::new(Patch::of_face(solid, *face)?)),
        Target::Plane(p) => Geo::Patch(Box::new(Patch::of_plane(*p))),
    })
}

/// The nearest candidate pair so far. Between two values equal to rounding
/// the exact one wins.
#[derive(Default)]
struct Best {
    found: Option<Closest>,
    /// Pairs farther than this are not looked for (`None`: no limit).
    reach: Option<f64>,
    /// A distance not above this ends the search.
    enough: f64,
}

impl Best {
    fn take(&mut self, a: DVec3, b: DVec3, exact: bool) {
        let d = a.distance(b);
        if !d.is_finite() {
            return;
        }
        let eps = 1e-12 * (1.0 + d);
        let better = match self.found {
            None => true,
            Some(c) => d < c.distance - eps || (d <= c.distance + eps && exact && !c.exact),
        };
        if better {
            self.found = Some(Closest {
                distance: d,
                a,
                b,
                exact,
            });
        }
    }

    fn distance(&self) -> f64 {
        self.found.map_or(f64::INFINITY, |c| c.distance)
    }

    /// What lies farther than this need not be measured.
    fn limit(&self) -> f64 {
        self.distance().min(self.reach.unwrap_or(f64::INFINITY))
    }

    /// Nothing nearer matters, or the operation was stopped.
    fn done(&self) -> bool {
        self.distance() <= self.enough || crate::interrupt::poll()
    }
}

fn analytic(c: &Curve) -> bool {
    matches!(c, Curve::Line(_) | Curve::Circle(_))
}

/// The closest points of `a` and `b`; `None` when an element cannot be
/// measured (a face of an invalid solid).
pub fn closest(a: &Target, b: &Target) -> Option<Closest> {
    let (ga, gb) = (geo(a)?, geo(b)?);
    let mut best = Best::default();
    pair(&ga, &gb, &mut best, false);
    best.found
}

/// Collects the candidates of `a` against `b`; `swap` records them as `b`,
/// `a` (the result keeps the caller's order).
fn pair(a: &Geo, b: &Geo, best: &mut Best, swap: bool) {
    let take = |p: DVec3, q: DVec3, exact: bool, best: &mut Best| {
        if swap {
            best.take(q, p, exact)
        } else {
            best.take(p, q, exact)
        }
    };
    match (a, b) {
        (Geo::Point(p), Geo::Point(q)) => take(*p, *q, true, best),
        (Geo::Point(p), Geo::Curve(c, r)) => {
            let q = c.eval(c.project_in(*p, r[0], r[1]));
            take(*p, q, analytic(c), best);
        }
        (Geo::Point(p), Geo::Patch(f)) => {
            if let Some((q, _)) = f.nearest(*p) {
                take(*p, q, f.analytic(), best);
            }
        }
        (Geo::Curve(c, r), Geo::Curve(d, s)) => {
            if let Some((p, q, exact)) = curve_curve(c, *r, d, *s, f64::INFINITY) {
                take(p, q, exact, best);
            }
        }
        (Geo::Curve(c, r), Geo::Patch(f)) => curve_patch(&Side::new(c, *r), f, best, swap),
        (Geo::Patch(f), Geo::Patch(g)) => patch_patch(f, g, best, swap, None),
        _ => pair(b, a, best, !swap),
    }
}

/// Closest points of two bounded curves; local minima that stay farther
/// than `limit` need not be found.
fn curve_curve(
    c: &Curve,
    r: [f64; 2],
    d: &Curve,
    s: [f64; 2],
    limit: f64,
) -> Option<(DVec3, DVec3, bool)> {
    if let (Curve::Line(l), Curve::Line(m)) = (c, d) {
        let (p, q) = segment_segment(l.eval(r[0]), l.eval(r[1]), m.eval(s[0]), m.eval(s[1]));
        return Some((p, q, true));
    }
    // Curves at a constant distance (coaxial circles, a circle and its
    // parallel copy) would keep the branch and bound from pruning: any pair
    // of nearest points is the answer.
    let pairs: Vec<(DVec3, DVec3)> = curve_samples(c, r)
        .into_iter()
        .map(|t| {
            let p = c.eval(t);
            (p, d.eval(d.project_in(p, s[0], s[1])))
        })
        .collect();
    let (lo, hi) = pairs
        .iter()
        .fold((f64::INFINITY, 0.0f64), |(lo, hi), (p, q)| {
            let x = p.distance(*q);
            (lo.min(x), hi.max(x))
        });
    let exact_geometry = analytic(c) && analytic(d);
    if hi - lo <= 1e-12 * (1.0 + hi) {
        let (p, q) = pairs[0];
        return Some((p, q, exact_geometry));
    }
    // Every point of the first is within a step of one of these, so beyond the
    // limit by more than a step at each the curves are nowhere nearer.
    let ts = curve_samples(c, r);
    let beyond = |(i, (p, q)): (usize, &(DVec3, DVec3))| {
        let beside = (ts[i.saturating_sub(1)], ts[(i + 1).min(ts.len() - 1)]);
        p.distance(*q) - way(c, beside.0, ts[i], beside.1) > limit
    };
    if pairs.iter().enumerate().all(beyond) {
        return None;
    }
    // The distance from a point of one curve to the other (bounded) curve is
    // continuous along the first: its local minima, from samples polished by
    // golden section, both ways round.
    let mut out: Option<(f64, DVec3, DVec3, bool)> = None;
    for (x, rx, y, ry, flip) in [(c, r, d, s, false), (d, s, c, r, true)] {
        let near = |t: f64| {
            let p = x.eval(t);
            (p, y.eval(y.project_in(p, ry[0], ry[1])))
        };
        let dist = |t: f64| {
            let (p, q) = near(t);
            p.distance(q)
        };
        let ts = curve_samples(x, rx);
        let ds: Vec<f64> = ts.iter().map(|&t| dist(t)).collect();
        for i in 0..ts.len() {
            let left = if i == 0 { f64::INFINITY } else { ds[i - 1] };
            let right = ds.get(i + 1).copied().unwrap_or(f64::INFINITY);
            if !(ds[i] <= left && ds[i] <= right) {
                continue;
            }
            let (a, b) = (ts[i.saturating_sub(1)], ts[(i + 1).min(ts.len() - 1)]);
            // The distance changes by no more than the way along the curve.
            if ds[i] - way(x, a, ts[i], b) > out.map_or(limit, |o| o.0.min(limit)) {
                continue;
            }
            let (t, v, converged) = golden(&dist, a, b);
            let (t, v) = if ds[i] < v { (ts[i], ds[i]) } else { (t, v) };
            if out.is_none_or(|o| v < o.0) {
                let (p, q) = near(t);
                let (p, q) = if flip { (q, p) } else { (p, q) };
                out = Some((v, p, q, exact_geometry && converged));
            }
        }
    }
    out.map(|(_, p, q, exact)| (p, q, exact))
}

/// An upper bound of how far the curve goes from its point at `t` to
/// either of its points at `a` and `b` close by (the chord, half longer).
fn way(c: &Curve, a: f64, t: f64, b: f64) -> f64 {
    let p = c.eval(t);
    1.5 * p.distance(c.eval(a)).max(p.distance(c.eval(b)))
}

/// Minimum of `f` on `[a, b]` by golden section; `(x, f(x), converged)`.
fn golden(f: &dyn Fn(f64) -> f64, mut a: f64, mut b: f64) -> (f64, f64, bool) {
    const G: f64 = 0.618_033_988_749_894_9;
    let tol = 1e-12 * (a.abs() + b.abs() + 1.0);
    let mut x1 = b - G * (b - a);
    let mut x2 = a + G * (b - a);
    let (mut f1, mut f2) = (f(x1), f(x2));
    for _ in 0..200 {
        if (b - a).abs() <= tol {
            break;
        }
        if f1 <= f2 {
            b = x2;
            x2 = x1;
            f2 = f1;
            x1 = b - G * (b - a);
            f1 = f(x1);
        } else {
            a = x1;
            x1 = x2;
            f1 = f2;
            x2 = a + G * (b - a);
            f2 = f(x2);
        }
    }
    let x = 0.5 * (a + b);
    (x, f(x), (b - a).abs() <= 10.0 * tol)
}

/// Parameters at which to sample a curve when looking for local minima.
fn curve_samples(c: &Curve, r: [f64; 2]) -> Vec<f64> {
    let n = match c {
        Curve::Line(_) => 32,
        Curve::Intersection(m) => {
            return std::iter::once(r[0])
                .chain(m.sample_params(r[0], r[1], 64))
                .chain(std::iter::once(r[1]))
                .collect()
        }
        _ => ((64.0 * (r[1] - r[0]) / TAU).ceil() as usize).max(8),
    };
    (0..=n)
        .map(|k| r[0] + (r[1] - r[0]) * k as f64 / n as f64)
        .collect()
}

fn curve_patch(side: &Side, f: &Patch, best: &mut Best, swap: bool) {
    if f.hull
        .is_some_and(|h| box_gap(&side.hull, &h) > best.limit())
    {
        return;
    }
    let (c, r) = (&side.curve, side.range);
    let take = |p: DVec3, q: DVec3, exact: bool, best: &mut Best| {
        if swap {
            best.take(q, p, exact)
        } else {
            best.take(p, q, exact)
        }
    };
    let exact_geometry = !matches!(c, Curve::Intersection(_) | Curve::Ellipse(_)) && f.analytic();
    // The curve's ends.
    for t in [r[0], r[1]] {
        let p = c.eval(t);
        if let Some((q, _)) = f.nearest(p) {
            take(p, q, exact_geometry, best);
        }
    }
    // The face's edges.
    for d in &f.edges {
        if box_gap(&side.hull, &d.hull) > best.limit() {
            continue;
        }
        if let Some((p, q, exact)) = curve_curve(c, r, &d.curve, d.range, best.limit()) {
            take(p, q, exact && f.analytic(), best);
        }
        if best.done() {
            return;
        }
    }
    // Crossings of the surface inside the face.
    if let Ok(hits) = curve_surface_in(c, r[0], r[1], &f.surface) {
        for h in &hits.hits {
            if f.inside(h.point) {
                take(h.point, h.point, exact_geometry, best);
            }
        }
        if hits.on_surface.is_some() {
            for t in curve_samples(c, r) {
                let p = c.eval(t);
                if f.inside(p) {
                    take(p, p, exact_geometry, best);
                    break;
                }
            }
        }
    }
    if best.done() {
        return;
    }
    // Local minima of the distance along the curve.
    let ts = curve_samples(c, r);
    let dist = |t: f64| f.nearest(c.eval(t)).map_or(f64::INFINITY, |(_, d)| d);
    // Far from the face's box, how far is enough: a lower bound beyond the
    // limit is never taken for a place to look closer at.
    let limit = best.limit();
    let ds: Vec<f64> = ts
        .iter()
        .map(|&t| match f.hull.map(|h| h.distance(c.eval(t))) {
            Some(d) if d > limit => d,
            _ => dist(t),
        })
        .collect();
    let flat = {
        let (lo, hi) = ds.iter().fold((f64::INFINITY, 0.0f64), |(lo, hi), &d| {
            (lo.min(d), hi.max(d))
        });
        hi - lo <= 1e-12 * (1.0 + hi)
    };
    for i in 0..ts.len() {
        let left = if i == 0 { f64::INFINITY } else { ds[i - 1] };
        let right = ds.get(i + 1).copied().unwrap_or(f64::INFINITY);
        if !(ds[i] <= left && ds[i] <= right) || !ds[i].is_finite() {
            continue;
        }
        let (a, b) = (ts[i.saturating_sub(1)], ts[(i + 1).min(ts.len() - 1)]);
        // The distance changes by no more than the way along the curve.
        if ds[i] - way(c, a, ts[i], b) > best.limit() {
            continue;
        }
        if best.done() {
            return;
        }
        let (t, _, converged) = if flat {
            (ts[i], ds[i], true)
        } else {
            golden(&dist, a, b)
        };
        let p = c.eval(t);
        if let Some((q, _)) = f.nearest(p) {
            take(p, q, exact_geometry && converged, best);
        }
        if flat {
            break;
        }
    }
}

/// Points of the curves where two surfaces cross, inside `region`.
fn crossing_points(a: &Surface, b: &Surface, region: &Aabb) -> Vec<DVec3> {
    let Ok(ss) = surface_surface(a, b, region) else {
        return Vec::new();
    };
    let mut out: Vec<DVec3> = ss.points().iter().map(|p| p.point).collect();
    for curve in ss.curves() {
        let [mut t0, mut t1] = curve.range();
        if let IsectGeom::Exact {
            curve: Curve::Line(l),
            ..
        } = &curve.geom
        {
            // Clip an unbounded line to the region.
            let c = region.center() - l.origin;
            let half = 0.5 * region.diagonal();
            let mid = c.dot(l.dir);
            t0 = t0.max(mid - half);
            t1 = t1.min(mid + half);
        }
        if !(t0.is_finite() && t1.is_finite()) || t1 < t0 {
            continue;
        }
        out.extend((0..=64).map(|k| curve.eval(t0 + (t1 - t0) * k as f64 / 64.0)));
    }
    out
}

/// Where two faces come near each other, as the triangles of their
/// tessellations tell ([`solids`]).
struct NearBy {
    /// The part of space where they may cross (`None`: they do not).
    meet: Option<Aabb>,
    /// Points on each to look for the nearest pair from.
    starts: (Vec<DVec3>, Vec<DVec3>),
}

/// A Newton step of the alternating projections from the point `p` of `from`:
/// near to where going over to `to` and back leads to the same point. `None`
/// when it does not come nearer.
fn leap(from: &Patch, to: &Patch, p: DVec3) -> Option<DVec3> {
    let gap = |p: DVec3| to.nearest(p).map(|(_, d)| d);
    let there_and_back = |p: DVec3| from.nearest(to.nearest(p)?.0).map(|(q, _)| q);
    let n = from.surface.normal(from.surface.project(p));
    // At the tip of a cone there is none.
    let x = n.try_normalize()?.any_orthonormal_vector();
    let e = [x, n.cross(x)];
    let flat = |v: DVec3| DVec2::new(v.dot(e[0]), v.dot(e[1]));
    let size = from.bounds.map_or(1.0, |b| b.diagonal());
    let h = 1e-5 * size;
    let moved = |k: usize| -> Option<DVec2> {
        let on = |s: f64| from.nearest(p + e[k] * s).map(|x| x.0);
        let (a, b) = (on(-h)?, on(h)?);
        // How far there and back moves a point near p, less the point itself.
        let still = |x: DVec3| there_and_back(x).map(|y| flat(y - x));
        Some((still(b)? - still(a)?) / (2.0 * h))
    };
    let (jx, jy) = (moved(0)?, moved(1)?);
    let r = flat(there_and_back(p)? - p);
    // Least squares: along a cylinder on a plane nothing asks to move.
    let (a, b, c) = (
        jx.length_squared() + 1e-14,
        jx.dot(jy),
        jy.length_squared() + 1e-14,
    );
    let (gx, gy) = (-jx.dot(r), -jy.dot(r));
    let det = a * c - b * b;
    let step = DVec2::new(c * gx - b * gy, a * gy - b * gx) / det;
    if !step.is_finite() || step.length() > size {
        return None;
    }
    let (q, _) = from.nearest(p + e[0] * step.x + e[1] * step.y)?;
    (gap(q)? < gap(p)?).then_some(q)
}

/// The nearest pair of two faces: of the edges of each with the other, where
/// their surfaces cross inside both, and between their insides.
/// `near`: what is known of where they are nearest.
fn patch_patch(f: &Patch, g: &Patch, best: &mut Best, swap: bool, near: Option<&NearBy>) {
    let take = |p: DVec3, q: DVec3, exact: bool, best: &mut Best| {
        if swap {
            best.take(q, p, exact)
        } else {
            best.take(p, q, exact)
        }
    };
    // Two unbounded planes.
    if let (None, None, Surface::Plane(p), Surface::Plane(q)) =
        (&f.chart, &g.chart, &f.surface, &g.surface)
    {
        let (n, m) = (p.normal(), q.normal());
        let a = p.origin;
        if n.cross(m).length() <= crate::tol::ANGULAR {
            take(a, a - m * m.dot(a - q.origin), true, best);
        } else {
            // A point of the line where they cross.
            let (d1, d2, nm) = (n.dot(p.origin), m.dot(q.origin), n.dot(m));
            let det = n.length_squared() * m.length_squared() - nm * nm;
            let x = (n * (d1 * m.length_squared() - d2 * nm)
                + m * (d2 * n.length_squared() - d1 * nm))
                / det;
            take(x, x, true, best);
        }
        return;
    }
    let exact_geometry = f.analytic() && g.analytic();
    // Edges of each against the other.
    for side in &f.edges {
        curve_patch(side, g, best, swap);
        if best.done() {
            return;
        }
    }
    for side in &g.edges {
        curve_patch(side, f, best, !swap);
        if best.done() {
            return;
        }
    }
    // Crossings inside both faces.
    let region = match (f.bounds, g.bounds) {
        _ if near.is_some() => near.and_then(|n| n.meet),
        (Some(a), Some(b)) => {
            let (lo, hi) = (a.min.max(b.min), a.max.min(b.max));
            let m = DVec3::splat(1e-6);
            (lo.cmple(hi + m).all()).then(|| Aabb::new(lo - m, hi + m))
        }
        (Some(a), None) | (None, Some(a)) => Some(a),
        (None, None) => None,
    };
    if let Some(region) = region {
        if region.is_valid() {
            for p in crossing_points(&f.surface, &g.surface, &region) {
                if f.inside(p) && g.inside(p) {
                    take(p, p, exact_geometry, best);
                    return;
                }
            }
        }
    }
    // Interior critical pairs: alternating projections.
    let descend = |from: &Patch, to: &Patch, swapped: bool, best: &mut Best| {
        let known = near.map(|n| if swapped { &n.starts.1 } else { &n.starts.0 });
        for &seed in known.unwrap_or(&from.seeds) {
            if best.done() {
                return;
            }
            let mut p = seed;
            let mut converged = false;
            let mut q = p;
            for round in 1..=160 {
                let Some((q1, _)) = to.nearest(p) else { break };
                let Some((p1, _)) = from.nearest(q1) else {
                    break;
                };
                let step = p1.distance(p);
                q = q1;
                p = p1;
                if step <= 1e-13 * (1.0 + p.length()) {
                    converged = true;
                    break;
                }
                // Between faces bent towards each other with little room each
                // round takes only a small part of the way that is left.
                if round % 8 == 0 {
                    p = leap(from, to, p).unwrap_or(p);
                }
            }
            let exact = exact_geometry && converged;
            if swap != swapped {
                best.take(q, p, exact);
            } else {
                best.take(p, q, exact);
            }
        }
    };
    descend(f, g, false, best);
    descend(g, f, true, best);
}

mod sags;
mod solids;
#[cfg(test)]
mod tests;

pub use sags::triangle_sags;
pub use solids::{nets_within, solids_within, Net};
