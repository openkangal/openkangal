// SPDX-License-Identifier: AGPL-3.0-or-later
//! Contacts of a curve and a surface of which one has no polynomial form,
//! from samples of their distance (docs/design/intersections.md §2,
//! "Sampled contacts").
//!
//! Where the two come near each other the samples must be finer than the
//! smallest radius of both: a blade with an edge of 0.2 mm asks for one every
//! hundredth of a millimetre. Everywhere else a few are enough, because the
//! distance to a surface changes no faster than one moves: a curve 5 mm away
//! meets nothing for the next 5 mm ([`Near`]).

use super::curve_surface::{deepest, speed_bound_in, RawHit, SKELETON_SPEED};
use super::implicit::{signed_to, Implicit};
use super::poly::{bisect, golden_min};
use super::{Contact, MarchedCurve};
use crate::curve::Curve;
use crate::surface::Surface;
use crate::tol;
use glam::{DVec2, DVec3};
use std::cell::Cell;

/// Radius of curvature below which the target can bend away between two
/// samples: the smallest radius of the surface (planes: none).
fn target_radius(imp: &Implicit, near: DVec3) -> f64 {
    match imp {
        Implicit::Surface(Surface::Plane(_)) => f64::INFINITY,
        Implicit::Surface(Surface::Cylinder(c)) => c.radius,
        Implicit::Surface(Surface::Sphere(s)) => s.radius,
        Implicit::Surface(Surface::Torus(t)) => t.minor.min(t.major - t.minor),
        Implicit::Surface(Surface::Extrusion(x)) => x.min_radius(),
        Implicit::Surface(Surface::Sweep(x)) => x.min_radius(),
        Implicit::Surface(Surface::Bspline(x)) => x.min_radius(),
        Implicit::Surface(Surface::Cone(c)) => {
            let l = c.frame.to_local(near);
            (l.x.hypot(l.y) * c.half_angle.cos().abs()).max(1e3 * tol::LINEAR)
        }
        Implicit::EllipticCylinder(e) => {
            let (a, b) = (e.a.max(e.b), e.a.min(e.b));
            b * b / a
        }
    }
}

/// Contacts of an intersection curve with `imp` on `[t0, t1]`; `None` when
/// the curve lies on the target there.
///
/// The curve has no polynomial form: its signed distance to the target is
/// sampled densely (finer than the skeleton, and than the radii of the
/// target and of the curve's own surfaces, so the distance is monotone or
/// has one extremum between samples), sign changes are bisected and minima
/// of `|distance|` refined by golden section (tangent contacts), as for the
/// analytic curves. Far from the target most samples are left out ([`Near`]).
pub(crate) fn marched_contacts(
    m: &MarchedCurve,
    t0: f64,
    t1: f64,
    imp: &Implicit,
) -> Option<Vec<RawHit>> {
    if let Implicit::Surface(s) = imp {
        // The curve lies on its own surfaces by construction.
        if super::coincident(s, &m.a).is_some() || super::coincident(s, &m.b).is_some() {
            return None;
        }
    }
    let ts = dense_params(m, t0, t1, Some(imp));
    from_samples(&|t| m.eval(t), &|t| m.tangent(t), &ts, SKELETON_SPEED, imp)
}

/// Contacts of a spline with `imp`, or of any curve with an extruded spline,
/// on `[t0, t1]`; `None` when the curve lies on the target there.
///
/// Neither has a polynomial form of low degree, so the exact signed distance
/// is sampled as for intersection curves: finer than the radii of curvature
/// of the curve and of the target, so that it is monotone or has one
/// extremum between samples. A line is only sampled where its projection
/// can reach the extrusion's curve (the control polygon's box).
pub(crate) fn sampled_contacts(
    curve: &Curve,
    t0: f64,
    t1: f64,
    imp: &Implicit,
) -> Option<Vec<RawHit>> {
    let target = target_radius(imp, curve.eval(t0));
    let (mut lo, mut hi) = (t0, t1);
    if let (Curve::Line(l), Implicit::Surface(Surface::Extrusion(x))) = (curve, imp) {
        let d = x.local_vec(l.dir);
        if d.length() <= tol::ANGULAR {
            // Along the extrusion: on it everywhere or nowhere.
            return (imp.sdist(l.eval(t0)).abs() > tol::LINEAR).then(Vec::new);
        }
        let (bl, bh) = x.bounds2();
        let grow = 10.0 * tol::LINEAR;
        let o = x.local(l.origin);
        for k in 0..2 {
            let (o, d, a, b) = (o[k], d[k], bl[k] - grow, bh[k] + grow);
            if d.abs() <= tol::ANGULAR {
                if o < a || o > b {
                    return Some(Vec::new());
                }
                continue;
            }
            let (s0, s1) = ((a - o) / d, (b - o) / d);
            lo = lo.max(s0.min(s1));
            hi = hi.min(s0.max(s1));
        }
        if lo > hi {
            return Some(Vec::new());
        }
    }
    if let Implicit::Surface(Surface::Bspline(s)) = imp {
        // Only where the curve can reach the control net's box.
        let (bl, bh) = s.bbox();
        let grow = DVec3::splat(10.0 * tol::LINEAR);
        let (bl, bh) = (bl - grow, bh + grow);
        if let Curve::Line(l) = curve {
            for k in 0..3 {
                let (o, d) = (l.origin[k], l.dir[k]);
                if d.abs() <= tol::ANGULAR {
                    if o < bl[k] || o > bh[k] {
                        return Some(Vec::new());
                    }
                    continue;
                }
                let (s0, s1) = ((bl[k] - o) / d, (bh[k] - o) / d);
                lo = lo.max(s0.min(s1));
                hi = hi.min(s0.max(s1));
            }
            if lo > hi {
                return Some(Vec::new());
            }
        }
    }
    let own = match curve {
        Curve::Spline(s) => s.min_radius(),
        // Over the range only: a short piece of a long curve (an
        // iso-curve of a dense surface) pays for that piece.
        Curve::Bspline(b) => crate::sweep::min_radius_in(b, lo, hi),
        Curve::Circle(c) => c.radius,
        Curve::Ellipse(e) => e.a.min(e.b).powi(2) / e.a.max(e.b),
        _ => f64::INFINITY,
    };
    let h = (0.05 * target.min(own)).max(10.0 * tol::LINEAR);
    let base = match curve {
        Curve::Spline(s) => s.sample_params(lo, hi, 64),
        Curve::Bspline(b) => crate::sweep::sample_params(b, lo, hi, 64),
        _ => vec![lo, hi],
    };
    let mut ts = vec![lo];
    for w in base.windows(2) {
        let len = curve.eval(w[0]).distance(curve.eval(0.5 * (w[0] + w[1])))
            + curve.eval(0.5 * (w[0] + w[1])).distance(curve.eval(w[1]));
        let pieces = ((len / h).ceil() as usize).clamp(4, 4096);
        for i in 1..=pieces {
            ts.push(if i == pieces {
                w[1]
            } else {
                w[0] + (w[1] - w[0]) * i as f64 / pieces as f64
            });
        }
    }
    let speed = speed_bound_in(curve, lo, hi);
    from_samples(&|t| curve.eval(t), &|t| curve.d1(t), &ts, speed, imp)
}

/// Below this distance every sample counts: the search for touching points
/// looks at places nearer than half of it.
const CLOSE_BY: f64 = 2e3 * tol::LINEAR;

/// How much farther than the curve can run the target must be for a stretch
/// to be left out.
const CLEAR: f64 = 1.5;

/// The samples of a curve at which it may meet its target, and the distances
/// there. Between two that do not follow each other in the full list the
/// curve stays farther than [`CLOSE_BY`] away.
struct Near<'a> {
    eval: &'a dyn Fn(f64) -> DVec3,
    all: &'a [f64],
    speed: f64,
    imp: &'a Implicit,
    ts: Vec<f64>,
    ds: Vec<f64>,
}

/// The distance at a sample, and the parameters it was measured to.
#[derive(Clone, Copy)]
struct Measured {
    d: f64,
    uv: Option<DVec2>,
}

impl<'a> Near<'a> {
    /// `None` when the operation was stopped meanwhile.
    fn of(
        eval: &'a dyn Fn(f64) -> DVec3,
        all: &'a [f64],
        speed: f64,
        imp: &'a Implicit,
    ) -> Option<Near<'a>> {
        let mut near = Near {
            eval,
            all,
            speed,
            imp,
            ts: Vec::new(),
            ds: Vec::new(),
        };
        let last = all.len() - 1;
        let first = near.measure(0, None);
        near.keep(0, first);
        if last > 0 {
            let end = near.measure(last, None);
            near.between([0, last], [first, end])?;
            near.keep(last, end);
        }
        Some(near)
    }

    fn keep(&mut self, k: usize, at: Measured) {
        self.ts.push(self.all[k]);
        self.ds.push(at.d);
    }

    /// The distance at sample `k`. Between two places on a free-form surface
    /// the foot is looked for from the parameters of one of them (`from`), and
    /// taken where it is on the surface.
    fn measure(&self, k: usize, from: Option<DVec2>) -> Measured {
        let p = (self.eval)(self.all[k]);
        let Implicit::Surface(Surface::Bspline(b)) = self.imp else {
            return Measured {
                d: self.imp.sdist(p),
                uv: None,
            };
        };
        let uv = from
            .and_then(|uv| b.project_from(p, uv, tol::LINEAR))
            .filter(|uv| b.within(*uv, 0.0))
            .unwrap_or_else(|| b.project(p));
        Measured {
            d: signed_to(b, uv, p),
            uv: Some(uv),
        }
    }

    /// Keeps the samples between `i` and `j` that are needed, in order.
    fn between(&mut self, [i, j]: [usize; 2], ends: [Measured; 2]) -> Option<()> {
        if j - i < 2 {
            return Some(());
        }
        if crate::interrupt::poll() {
            return None;
        }
        let k = i.midpoint(j);
        let on = ends.iter().all(|e| e.d.abs() <= tol::LINEAR);
        let at = self.measure(k, ends[0].uv.filter(|_| on));
        let t = self.all[k];
        let run = self.speed * (t - self.all[i]).max(self.all[j] - t);
        let clear = at.d.abs() > CLEAR * run + CLOSE_BY;
        if !clear {
            self.between([i, k], [ends[0], at])?;
        }
        self.keep(k, at);
        if !clear {
            self.between([k, j], [at, ends[1]])?;
        }
        Some(())
    }
}

/// How near a free-form surface a place must be for the next foot to be looked
/// for from its foot alone.
const BESIDE: f64 = 100.0 * tol::LINEAR;

/// The signed distance to `imp` along the curve. A search closes in on one
/// place of a free-form surface: once it is [`BESIDE`] it, the foot is followed
/// from call to call instead of being looked for over the whole surface.
fn follower<'a>(eval: &'a dyn Fn(f64) -> DVec3, imp: &'a Implicit) -> impl Fn(f64) -> f64 + 'a {
    let foot: Cell<Option<DVec2>> = Cell::new(None);
    move |t| {
        let p = eval(t);
        let Implicit::Surface(Surface::Bspline(b)) = imp else {
            return imp.sdist(p);
        };
        let uv = (foot.get())
            .and_then(|uv| b.project_from(p, uv, BESIDE))
            .filter(|uv| b.within(*uv, 0.0))
            .unwrap_or_else(|| b.project(p));
        let d = signed_to(b, uv, p);
        foot.set((d.abs() <= BESIDE).then_some(uv));
        d
    }
}

/// The contact analysis of [`marched_contacts`] and [`sampled_contacts`]:
/// `ts` are samples as dense as a contact needs, `speed` is how fast the
/// curve runs between them at most.
fn from_samples(
    eval: &dyn Fn(f64) -> DVec3,
    tangent: &dyn Fn(f64) -> DVec3,
    ts: &[f64],
    speed: f64,
    imp: &Implicit,
) -> Option<Vec<RawHit>> {
    let dist = follower(eval, imp);
    let Some(near) = Near::of(eval, ts, speed, imp) else {
        return Some(Vec::new());
    };
    let (ts, ds) = (near.ts, near.ds);
    let inside = |d: f64| d.abs() <= tol::LINEAR;
    if ds.iter().all(|&d| inside(d)) {
        return None;
    }
    let edge = |out: f64, inn: f64| {
        let g = |t: f64| dist(t).abs() - tol::LINEAR;
        bisect(g, out, inn, g(out))
    };
    let mut hits: Vec<RawHit> = Vec::new();
    let n = ts.len();
    let hit = |t: f64, contact: Contact, band: [f64; 2]| {
        let p = eval(t);
        let tan = tangent(t).normalize_or_zero();
        let angle = tan.dot(imp.grad(p)).abs().min(1.0).asin();
        let singular = match imp {
            Implicit::Surface(s @ Surface::Cone(_)) => s.pole_at(p, tol::LINEAR).is_some(),
            _ => false,
        };
        RawHit {
            t,
            band: [band[0].min(t), band[1].max(t)],
            contact: if singular { Contact::Singular } else { contact },
            angle,
        }
    };
    for i in 0..n.saturating_sub(1) {
        let (ta, tb, da, db) = (ts[i], ts[i + 1], ds[i], ds[i + 1]);
        if (da < 0.0) != (db < 0.0) && da != 0.0 && db != 0.0 {
            let t = bisect(&dist, ta, tb, da);
            let lo = if inside(da) { ta } else { edge(ta, t) };
            let hi = if inside(db) { tb } else { edge(tb, t) };
            hits.push(hit(t, Contact::Transversal, [lo, hi]));
        } else if da == 0.0 {
            hits.push(hit(ta, Contact::Transversal, [ta, ta]));
        }
    }
    if ds[n - 1] == 0.0 {
        hits.push(hit(ts[n - 1], Contact::Transversal, [ts[n - 1], ts[n - 1]]));
    }
    // Minima of |distance| without a sign change: tangent contacts.
    for i in 1..n.saturating_sub(1) {
        let (a, b, c) = (ds[i - 1].abs(), ds[i].abs(), ds[i + 1].abs());
        let same = (ds[i - 1] < 0.0) == (ds[i] < 0.0) && (ds[i] < 0.0) == (ds[i + 1] < 0.0);
        if !(same && b <= a && b <= c && b <= 0.5 * CLOSE_BY) {
            continue;
        }
        let (t, d) = golden_min(|t| dist(t).abs(), ts[i - 1], ts[i + 1], 120);
        if d > tol::LINEAR || hits.iter().any(|h| h.band[0] <= t && t <= h.band[1]) {
            continue;
        }
        let lo = if inside(ds[i - 1]) {
            ts[i - 1]
        } else {
            edge(ts[i - 1], t)
        };
        let hi = if inside(ds[i + 1]) {
            ts[i + 1]
        } else {
            edge(ts[i + 1], t)
        };
        // The distance may still change sign inside the band (a crossing at
        // a grazing angle): decide by the sign at the band's ends.
        let crosses = (dist(lo) < 0.0) != (dist(hi) < 0.0);
        let t = if crosses {
            t
        } else {
            deepest(&dist, lo, hi, ds[i - 1], t)
        };
        hits.push(hit(
            t,
            if crosses {
                Contact::Transversal
            } else {
                Contact::Tangent
            },
            [lo, hi],
        ));
    }
    // A sign change across a jump of the distance (past the edge of a
    // bounded patch) is not a contact.
    hits.retain(|h| dist(h.t).abs() <= 10.0 * tol::LINEAR);
    hits.sort_by(|a, b| a.t.total_cmp(&b.t));
    // Contacts whose bands overlap are one contact.
    let mut out: Vec<RawHit> = Vec::new();
    for h in hits {
        match out.last_mut() {
            Some(last) if h.band[0] <= last.band[1] => {
                last.band[1] = last.band[1].max(h.band[1]);
                if h.contact == Contact::Transversal {
                    last.contact = Contact::Transversal;
                }
            }
            _ => out.push(h),
        }
    }
    Some(out)
}

/// Samples of an intersection curve on `[t0, t1]` finer than its skeleton
/// and than the radii of its surfaces (for distance searches).
pub(crate) fn marched_samples(m: &MarchedCurve, t0: f64, t1: f64) -> Vec<f64> {
    dense_params(m, t0, t1, None)
}

/// Parameters on `[t0, t1]` dense enough that the signed distance to `imp`
/// has at most one extremum between neighbours.
fn dense_params(m: &MarchedCurve, t0: f64, t1: f64, imp: Option<&Implicit>) -> Vec<f64> {
    let own = [&m.a, &m.b]
        .iter()
        .map(|s| target_radius(&Implicit::Surface((*s).clone()), m.eval(0.5 * (t0 + t1))))
        .fold(f64::INFINITY, f64::min);
    let mut ts = vec![t0];
    let mut knots: Vec<f64> = Vec::new();
    let len = m.range()[1];
    let closed = m.is_closed();
    for &p in &m.params {
        for k in -1..=1 {
            if k != 0 && !closed {
                continue;
            }
            let q = p + k as f64 * len;
            if q > t0 && q < t1 {
                knots.push(q);
            }
        }
    }
    knots.push(t1);
    knots.sort_by(f64::total_cmp);
    let mut prev = t0;
    for &k in &knots {
        let span = k - prev;
        if span <= 0.0 {
            continue;
        }
        let r = imp
            .map_or(f64::INFINITY, |imp| {
                target_radius(imp, m.eval(0.5 * (prev + k)))
            })
            .min(own);
        let h = (0.05 * r).max(10.0 * tol::LINEAR);
        let pieces = ((span / h).ceil() as usize).clamp(4, 4096);
        for i in 1..=pieces {
            ts.push(if i == pieces {
                k
            } else {
                prev + span * i as f64 / pieces as f64
            });
        }
        prev = k;
    }
    ts
}

#[cfg(test)]
#[path = "sampled_tests.rs"]
mod tests;
