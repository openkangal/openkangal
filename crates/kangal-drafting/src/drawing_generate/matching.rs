// SPDX-License-Identifier: AGPL-3.0-or-later
//! Finding what a design dimension measures among the edges of a view.

use super::steps::turned;
use super::{Anchor, DesignDim, DesignKind, Sort, SQUARE};
use crate::drawing::{CachedPrim, View};
use crate::drawing_dim::{
    self as dd, DimKind, DimOrientation, Dimension, GeomRef, RefPoint, DEFAULT_OFFSET,
};
use glam::{DVec2, DVec3};
use kangal_kernel::hlr::ViewFrame;

pub(super) fn tol_of(p: DVec2) -> f64 {
    1e-5 * (1.0 + p.length())
}

pub(super) fn in_plane(f: &ViewFrame, d: DVec3) -> Option<DVec2> {
    let look = f.look();
    let d = d.try_normalize()?;
    (d.dot(look).abs() < SQUARE).then(|| DVec2::new(d.dot(f.x), d.dot(f.y)).normalize())
}

/// Every whole-edge reference of view `v` (pieces joined), once each.
pub(super) fn edges(v: &View) -> Vec<(GeomRef, bool)> {
    let mut out: Vec<(GeomRef, bool)> = Vec::new();
    for e in &v.cache.edges {
        let Some(r) = dd::reference_to(v, e) else {
            continue;
        };
        if let Some(o) = out.iter_mut().find(|o| o.0 == r) {
            o.1 |= e.visible;
            continue;
        }
        out.push((r, e.visible));
    }
    // Visible edges first: what the reader sees is what is measured.
    out.sort_by_key(|(_, visible)| !*visible);
    out
}

/// A reference to the point `p` of view `v`: an end of a line or arc, or
/// a circle's centre, lines first.
fn point_ref(all: &[(GeomRef, bool)], p: DVec2) -> Option<GeomRef> {
    let tol = tol_of(p);
    let mut fallback = None;
    for (r, _) in all {
        let candidates: Vec<RefPoint> = match r.last {
            CachedPrim::Line { .. } => vec![RefPoint::Start, RefPoint::End],
            CachedPrim::Arc { .. } => vec![RefPoint::Start, RefPoint::End, RefPoint::Center],
            CachedPrim::Circle { .. } => vec![RefPoint::Center],
            CachedPrim::Polyline { .. } => vec![],
        };
        for k in candidates {
            let mut c = r.clone();
            c.point = Some(k);
            if c.point().distance(p) <= tol {
                if matches!(r.last, CachedPrim::Line { .. }) {
                    return Some(c);
                }
                fallback.get_or_insert(c);
            }
        }
    }
    fallback
}

/// A reference to a whole line of view `v` on the line through `a` and
/// `b`, the one overlapping `a`-`b` most.
pub(super) fn line_ref(all: &[(GeomRef, bool)], a: DVec2, b: DVec2) -> Option<GeomRef> {
    let d = (b - a).try_normalize()?;
    let n = DVec2::new(-d.y, d.x);
    let tol = tol_of(a).max(tol_of(b));
    let (lo, hi) = {
        let (s, t) = (a.dot(d), b.dot(d));
        (s.min(t), s.max(t))
    };
    let mut best: Option<(GeomRef, f64)> = None;
    for (r, _) in all {
        let Some((p, q)) = r.line() else {
            continue;
        };
        if (p - a).dot(n).abs() > tol || (q - a).dot(n).abs() > tol {
            continue;
        }
        let (s, t) = (p.dot(d), q.dot(d));
        let overlap = s.max(t).min(hi) - s.min(t).max(lo);
        if best.as_ref().is_none_or(|(_, o)| overlap > *o + tol) {
            best = Some((r.clone(), overlap));
        }
    }
    best.map(|(r, _)| r)
}

/// A reference to the longest line of view `v` on the plane through `p`
/// with normal `n`, seen edge-on.
pub(super) fn plane_ref(
    all: &[(GeomRef, bool)],
    f: &ViewFrame,
    p: DVec3,
    n: DVec3,
) -> Option<GeomRef> {
    let n2 = in_plane(f, n)?;
    let level = f.to_plane(p).dot(n2);
    let mut best: Option<(GeomRef, f64)> = None;
    for (r, _) in all {
        let Some((a, b)) = r.line() else { continue };
        let tol = tol_of(a).max(tol_of(b));
        if (a.dot(n2) - level).abs() > tol || (b.dot(n2) - level).abs() > tol {
            continue;
        }
        let long = a.distance(b);
        if best.as_ref().is_none_or(|(_, l)| long > *l + tol) {
            best = Some((r.clone(), long));
        }
    }
    best.map(|(r, _)| r)
}

/// The length between two planes square to `dir`, by a line on each.
fn between(
    all: &[(GeomRef, bool)],
    f: &ViewFrame,
    [a, b]: [DVec3; 2],
    dir: DVec3,
) -> Option<Dimension> {
    let (ra, rb) = (plane_ref(all, f, a, dir)?, plane_ref(all, f, b, dir)?);
    let kind = DimKind::Linear {
        orientation: DimOrientation::Auto,
    };
    Some(Dimension::new(0, kind, vec![ra, rb], f.to_plane(a)))
}

/// Where the text of radius or diameter `kind` of `r` goes: outside the
/// circle, over the middle of an arc.
fn round_at(v: &View, kind: DimKind, r: &GeomRef) -> DVec2 {
    let spacing = dd::Spacing::default();
    let at = Dimension::default_at(kind, std::slice::from_ref(r), v.scale, &spacing);
    let (CachedPrim::Arc { start, end, .. }, Some((c, _))) = (&r.last, r.circle()) else {
        return at;
    };
    let middle = start + (end - start).rem_euclid(std::f64::consts::TAU) / 2.0;
    c + DVec2::from_angle(middle) * at.distance(c)
}

/// The radius or diameter of the circle or arc about `c` with `radius`.
pub(super) fn round(
    v: &View,
    all: &[(GeomRef, bool)],
    (c, radius): (DVec2, f64),
    diameter: bool,
) -> Option<Dimension> {
    let tol = tol_of(c) + 1e-6 * radius;
    let r = all.iter().find_map(|(r, _)| {
        let (rc, rr) = r.circle()?;
        (rc.distance(c) <= tol && (rr - radius).abs() <= tol).then(|| r.clone())
    })?;
    let kind = if diameter {
        DimKind::Diameter
    } else {
        DimKind::Radius
    };
    let at = round_at(v, kind, &r);
    Some(Dimension::new(0, kind, vec![r], at))
}

/// The chamfer seen from `a` to `b`, against the reference that gives it
/// the length `value`.
fn chamfer(
    v: &View,
    all: &[(GeomRef, bool)],
    (a, b): (DVec2, DVec2),
    value: f64,
) -> Option<Dimension> {
    let r = whole_line(all, a, b)?;
    let middle = (a + b) / 2.0;
    let center = super::view_box(v).map_or(middle, |(lo, hi)| (lo + hi) / 2.0);
    let mut out = (b - a).perp().normalize_or_zero();
    if out.dot(middle - center) < 0.0 {
        out = -out;
    }
    let at = middle + out * DEFAULT_OFFSET / v.scale.max(1e-9);
    let fits = |d: &Dimension| measures(d, value);
    let alone = Dimension::new(0, DimKind::Chamfer, vec![r.clone()], at);
    if fits(&alone) {
        return Some(alone);
    }
    let touches = |p: DVec2| p.distance(a) <= tol_of(a) || p.distance(b) <= tol_of(b);
    all.iter().find_map(|(o, _)| {
        let (p, q) = o.line().filter(|_| *o != r)?;
        let against = Dimension::new(0, DimKind::Chamfer, vec![r.clone(), o.clone()], at);
        ((touches(p) || touches(q)) && fits(&against)).then_some(against)
    })
}

/// The line that runs exactly from `a` to `b`.
pub(super) fn whole_line(all: &[(GeomRef, bool)], a: DVec2, b: DVec2) -> Option<GeomRef> {
    let tol = tol_of(a).max(tol_of(b));
    all.iter().find_map(|(r, _)| {
        let (p, q) = r.line()?;
        let same = (p.distance(a) <= tol && q.distance(b) <= tol)
            || (p.distance(b) <= tol && q.distance(a) <= tol);
        same.then(|| r.clone())
    })
}

/// The reference standing for `anchor` in the view: the line itself, or
/// a point of it (a line seen end-on, or no edge along it).
pub(super) fn anchor_ref(
    all: &[(GeomRef, bool)],
    f: &ViewFrame,
    anchor: &Anchor,
) -> Option<GeomRef> {
    match *anchor {
        Anchor::Point(p) => point_ref(all, f.to_plane(p)),
        Anchor::Plane(p, n) => plane_ref(all, f, p, n),
        Anchor::Line(a, b) => {
            let (a2, b2) = (f.to_plane(a), f.to_plane(b));
            if a2.distance(b2) > tol_of(a2) {
                if let Some(r) = line_ref(all, a2, b2) {
                    return Some(r);
                }
            }
            point_ref(all, a2).or_else(|| point_ref(all, b2))
        }
    }
}

/// The orientation that measures along `d` (view plane, unit).
pub(super) fn orientation_along(d: DVec2) -> DimOrientation {
    if d.y.abs() < SQUARE {
        DimOrientation::Horizontal
    } else if d.x.abs() < SQUARE {
        DimOrientation::Vertical
    } else {
        DimOrientation::Aligned
    }
}

/// The distance `value` along `d` between what `refs` stand for.
pub(super) fn distance(refs: [GeomRef; 2], d: DVec2, at: DVec2, value: f64) -> Option<Dimension> {
    let [a, b] = &refs;
    if a == b {
        return None;
    }
    // A line measures along its normal; two points along `d`, which must be
    // the way from one to the other.
    let orientation = if a.line().is_some() || b.line().is_some() {
        DimOrientation::Auto
    } else {
        let (p, q) = (a.point(), b.point());
        let o = orientation_along(d);
        let beside = (q - p).perp_dot(d).abs() > tol_of(p).max(tol_of(q));
        if o == DimOrientation::Aligned && beside {
            return None;
        }
        o
    };
    let made = Dimension::new(0, DimKind::Linear { orientation }, refs.to_vec(), at);
    measures(&made, value).then_some(made)
}

/// Does `made` say `value`?
fn measures(made: &Dimension, value: f64) -> bool {
    let along = made.measured();
    along.is_some_and(|m| (m - value).abs() <= 1e-6 * (1.0 + value))
}

/// A dimension of view `v` (id 0, `at` not placed yet) showing `dim`, if
/// the view shows what it measures, and the edges it stands for: one that
/// the view shows at several places says how many (`4x R5`).
pub(super) fn match_view(
    v: &View,
    all: &[(GeomRef, bool)],
    dim: &DesignDim,
) -> Option<(Dimension, Vec<Vec<GeomRef>>)> {
    let value = dim.shown();
    let mut places = std::iter::once(&dim.kind).chain(&dim.also);
    let mut first = places.find_map(|k| match_kind(v, all, k, value))?;
    let mut found = vec![first.refs.clone()];
    if dim.kind.sort() == Sort::Round {
        for other in places.filter_map(|k| match_kind(v, all, k, value)) {
            if !found.contains(&other.refs) {
                found.push(other.refs);
            }
        }
    }
    if found.len() > 1 {
        first.prefix = format!("{}x {}", found.len(), first.prefix);
    }
    Some((first, found))
}

/// The dimension of `kind`, kept only when it measures `value`.
fn match_kind(
    v: &View,
    all: &[(GeomRef, bool)],
    kind: &DesignKind,
    value: f64,
) -> Option<Dimension> {
    if v.cache.edges.is_empty() {
        return None;
    }
    let f = v.frame.view_frame();
    let linear = |o: DimOrientation| DimKind::Linear { orientation: o };
    let made = match *kind {
        DesignKind::Length { a, b } => {
            let d = in_plane(&f, b - a)?;
            let (a2, b2) = (f.to_plane(a), f.to_plane(b));
            // The line itself, when an edge runs exactly from end to end;
            // else its ends; else what ends it (its corners are rounded).
            let along = linear(orientation_along(d));
            let ends = || Some(vec![point_ref(all, a2)?, point_ref(all, b2)?]);
            match whole_line(all, a2, b2).map(|r| vec![r]).or_else(ends) {
                Some(refs) => Dimension::new(0, along, refs, a2),
                None => between(all, &f, [a, b], b - a)?,
            }
        }
        DesignKind::Distance { a, b, dir } => {
            let d = in_plane(&f, dir)?;
            let (ra, rb) = (anchor_ref(all, &f, &a)?, anchor_ref(all, &f, &b)?);
            distance([ra, rb], d, f.to_plane(a_point(&a)), value)?
        }
        DesignKind::Round {
            center,
            normal,
            radius,
            diameter,
        } => {
            if normal.normalize().dot(f.look()).abs() < 1.0 - SQUARE {
                return None;
            }
            round(v, all, (f.to_plane(center), radius), diameter)?
        }
        DesignKind::Ring {
            center,
            axis,
            major,
            minor,
        } => {
            let d = in_plane(&f, axis)?;
            let c = f.to_plane(center);
            let out = DVec2::new(-d.y, d.x) * major;
            let side = |s: f64| round(v, all, (c + out * s, minor), false);
            side(1.0).or_else(|| side(-1.0))?
        }
        DesignKind::Turned { axis, radius, at } => turned(v, all, (axis, at), radius)?,
        DesignKind::Chamfer { a, b, along } => {
            if along.dot(f.look()).abs() < 1.0 - SQUARE {
                return None;
            }
            chamfer(v, all, (f.to_plane(a), f.to_plane(b)), value)?
        }
        DesignKind::Cone { axis, rims } => {
            let d = in_plane(&f, axis)?;
            let n = DVec2::new(-d.y, d.x);
            let side = |s: f64| {
                let [a, b] = rims.map(|(c, r)| f.to_plane(c) + n * r * s);
                chamfer(v, all, (a, b), value)
            };
            side(1.0).or_else(|| side(-1.0))?
        }
        DesignKind::Angle { a, b } => {
            in_plane(&f, a.1 - a.0)?;
            in_plane(&f, b.1 - b.0)?;
            let ra = line_ref(all, f.to_plane(a.0), f.to_plane(a.1))?;
            let rb = line_ref(all, f.to_plane(b.0), f.to_plane(b.1))?;
            let mut d = Dimension::new(0, DimKind::Angle, vec![ra, rb], DVec2::ZERO);
            // The sector that holds the design angle (its supplement lies
            // in the next sector round).
            let (l1, l2) = (d.refs[0].line()?, d.refs[1].line()?);
            if dd::parallel(l1, l2) {
                return None;
            }
            let vertex = intersection(l1, l2)?;
            let u1 = away(l1, vertex);
            let u2 = away(l2, vertex);
            let reach = l1.0.distance(l1.1).min(l2.0.distance(l2.1)) * 0.6
                + DEFAULT_OFFSET / v.scale.max(1e-9);
            let found = [u1 + u2, -(u1 + u2), u1 - u2, u2 - u1]
                .into_iter()
                .filter_map(|b| b.try_normalize())
                .find(|b| {
                    d.at = (vertex + *b * reach).to_array();
                    measures(&d, value)
                });
            found?;
            d
        }
        DesignKind::Extent { base, dir } => {
            let d = in_plane(&f, dir)?;
            let c0 = f.to_plane(base).dot(d);
            let len = value;
            let r = all.iter().find_map(|(r, _)| {
                let (p, q) = r.line()?;
                let along = (q - p).try_normalize()?;
                if along.perp_dot(d).abs() > SQUARE {
                    return None;
                }
                let (s, t) = (p.dot(d), q.dot(d));
                let (lo, hi) = (s.min(t), s.max(t));
                let tol = tol_of(p).max(tol_of(q)) + 1e-6 * len;
                let up = (lo - c0).abs() <= tol && (hi - c0 - len).abs() <= tol;
                let down = (hi - c0).abs() <= tol && (lo - c0 + len).abs() <= tol;
                (up || down).then(|| r.clone())
            });
            match r {
                Some(r) => {
                    let at = r.point();
                    Dimension::new(0, linear(orientation_along(d)), vec![r], at)
                }
                // No edge runs the whole way: from end face to end face.
                None => [len, -len]
                    .into_iter()
                    .find_map(|l| between(all, &f, [base, base + dir * l], dir))?,
            }
        }
    };
    measures(&made, value).then_some(made)
}

pub(super) fn a_point(a: &Anchor) -> DVec3 {
    match *a {
        Anchor::Point(p) | Anchor::Line(p, _) | Anchor::Plane(p, _) => p,
    }
}

fn intersection(l1: (DVec2, DVec2), l2: (DVec2, DVec2)) -> Option<DVec2> {
    let (d1, d2) = (l1.1 - l1.0, l2.1 - l2.0);
    let den = d1.perp_dot(d2);
    if den.abs() < 1e-12 {
        return None;
    }
    let t = (l2.0 - l1.0).perp_dot(d2) / den;
    Some(l1.0 + d1 * t)
}

/// The unit direction from `vertex` along line `l` to its far end.
fn away(l: (DVec2, DVec2), vertex: DVec2) -> DVec2 {
    let far = if l.0.distance(vertex) >= l.1.distance(vertex) {
        l.0
    } else {
        l.1
    };
    (far - vertex).normalize_or_zero()
}
