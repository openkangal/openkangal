// SPDX-License-Identifier: AGPL-3.0-or-later

//! The equations of Symmetry (points or whole curves about a line) and of
//! point equidistance (docs/design/symmetry.md).

use std::f64::consts::FRAC_PI_2;
use std::sync::Arc;

use glam::DVec2;
use kangal_solve::{Affine, Kind, Numeric, ParamId, Point};

use super::{equal, linear, p_mid, Model};
use crate::sketch::{Geom, Part, Ref};

/// `p` and `q` mirror images across the line `axis`; `ccw` is the way the
/// segment from `p` to `q` turns from the axis.
fn points(m: &mut Model, p: Point, q: Point, axis: (Point, Point), ccw: bool) -> Vec<Kind> {
    // The middle of p q, as auxiliary unknowns, lies on the axis, and p → q
    // is perpendicular to it.
    let mid = (p_mid(m, p, q, 0), p_mid(m, p, q, 1));
    vec![
        linear(vec![(mid.0, 2.0), (p.0, -1.0), (q.0, -1.0)], 0.0),
        linear(vec![(mid.1, 2.0), (p.1, -1.0), (q.1, -1.0)], 0.0),
        Kind::PointLine {
            p: mid,
            a: axis.0,
            b: axis.1,
            d: Affine::value(0.0),
        },
        Kind::Angle {
            a1: axis.0,
            b1: axis.1,
            a2: p,
            b2: q,
            angle: if ccw { FRAC_PI_2 } else { -FRAC_PI_2 },
        },
    ]
}

/// [`points`] turned the way the two points stand now.
fn standing(m: &mut Model, p: Point, q: Point, axis: (Point, Point)) -> Vec<Kind> {
    let u = m.at(axis.1) - m.at(axis.0);
    let ccw = u.perp_dot(m.at(q) - m.at(p)) >= 0.0;
    points(m, p, q, axis, ccw)
}

/// Where `p` would be seen in the axis, as the sketch stands.
fn image(m: &Model, p: Point, axis: (Point, Point)) -> DVec2 {
    let a = m.at(axis.0);
    let d = (m.at(axis.1) - a).normalize_or(DVec2::X);
    let along = a + d * (m.at(p) - a).dot(d);
    2.0 * along - m.at(p)
}

/// The equations of `ConstraintKind::Symmetric`: two points (`ccw` as
/// stored), or two whole curves of the same kind.
pub(super) fn equations(
    m: &mut Model,
    a: &Ref,
    b: &Ref,
    axis: &Ref,
    ccw: bool,
) -> Option<Vec<Kind>> {
    let axis = m.line(axis)?;
    if a.part != Part::Curve {
        let (p, q) = (m.point(a)?, m.point(b)?);
        return Some(points(m, p, q, axis, ccw));
    }
    let (Geom::Element(i), Geom::Element(j)) = (a.geom, b.geom) else {
        return None;
    };
    let (u, v) = (m.unknowns(i)?.to_vec(), m.unknowns(j)?.to_vec());
    let spline = (m.spline(i), m.spline(j));
    let ellipse = (m.ellipse_kind(i), m.ellipse_kind(j));
    let at = |u: &[ParamId], k: usize| (u[k], u[k + 1]);
    let gap = |m: &Model, p: Point, q: Point| image(m, p, axis).distance(m.at(q));
    let mut pairs: Vec<(Point, Point)> = Vec::new();
    let mut out = Vec::new();
    match (spline, ellipse) {
        ((Some(c), Some(d)), _) => {
            if c != d || u.len() != v.len() {
                return None;
            }
            let handles = m.handles(i).to_vec();
            if handles != m.handles(j) {
                return None;
            }
            let n = u.len() / 2 - handles.len();
            // An open spline drawn the other way round pairs backwards.
            let back = !c && gap(m, at(&u, 0), at(&v, 2 * n - 2)) < gap(m, at(&u, 0), at(&v, 0));
            for k in 0..n {
                let l = if back { n - 1 - k } else { k };
                pairs.push((at(&u, 2 * k), at(&v, 2 * l)));
            }
            if back && !handles.is_empty() {
                return None;
            }
            for k in n..n + handles.len() {
                pairs.push((at(&u, 2 * k), at(&v, 2 * k)));
            }
        }
        (_, (Some(c), Some(d))) => {
            if c != d {
                return None;
            }
            let (cu, cv) = (at(&u, 0), at(&v, 0));
            pairs.push((cu, cv));
            // Either end of the other's axis may be the image.
            let opposite = [0, 1].map(|k| {
                let (c, major) = if k == 0 { (cv.0, v[2]) } else { (cv.1, v[3]) };
                let o = m.sys.param(2.0 * m.sys.value(c) - m.sys.value(major));
                out.push(linear(vec![(o, 1.0), (c, -2.0), (major, 1.0)], 0.0));
                o
            });
            let (major, far) = (at(&v, 2), (opposite[0], opposite[1]));
            let near = if gap(m, at(&u, 2), major) <= gap(m, at(&u, 2), far) {
                major
            } else {
                far
            };
            pairs.push((at(&u, 2), near));
            out.push(equal(u[4], v[4]));
            if c {
                // A mirrored arc runs the other way round.
                pairs.push((at(&u, 5), at(&v, 7)));
                pairs.push((at(&u, 7), at(&v, 5)));
                // The minor axis and the ends already give the major one.
                pairs.remove(1);
            }
        }
        ((None, None), (None, None)) => match (u.len(), v.len()) {
            (4, 4) => {
                let straight = gap(m, at(&u, 0), at(&v, 0)) <= gap(m, at(&u, 0), at(&v, 2));
                let (s, e) = if straight { (0, 2) } else { (2, 0) };
                pairs.push((at(&u, 0), at(&v, s)));
                pairs.push((at(&u, 2), at(&v, e)));
            }
            (3, 3) => {
                pairs.push((at(&u, 0), at(&v, 0)));
                out.push(equal(u[2], v[2]));
            }
            (7, 7) => {
                pairs.push((at(&u, 3), at(&v, 5)));
                pairs.push((at(&u, 5), at(&v, 3)));
                out.push(equal(u[2], v[2]));
            }
            (2, 2) => pairs.push((at(&u, 0), at(&v, 0))),
            _ => return None,
        },
        _ => return None,
    }
    for (p, q) in pairs {
        out.extend(standing(m, p, q, axis));
    }
    Some(out)
}

/// The equations of point `p` equally far from `a` and `b`: two points, or
/// two lines, where `side` says whether the signed distances agree (+1) or
/// are opposite (-1).
pub(super) fn equidistant(m: &Model, p: &Ref, a: &Ref, b: &Ref, side: i8) -> Option<Vec<Kind>> {
    let p = m.point(p)?;
    let mut params = vec![p.0, p.1];
    let kind = if let (Some(s), Some(t)) = (m.line(a), m.line(b)) {
        for q in [s.0, s.1, t.0, t.1] {
            params.extend([q.0, q.1]);
        }
        let side = f64::from(side);
        Numeric(Arc::new(move |v: &[f64]| {
            let at = |k: usize| DVec2::new(v[k], v[k + 1]);
            let off = |k: usize| {
                let d = (at(k + 2) - at(k)).normalize_or(DVec2::X);
                d.perp_dot(at(0) - at(k))
            };
            off(2) - side * off(6)
        }))
    } else {
        let (s, t) = (m.point(a)?, m.point(b)?);
        params.extend([s.0, s.1, t.0, t.1]);
        Numeric(Arc::new(|v: &[f64]| {
            let at = |k: usize| DVec2::new(v[k], v[k + 1]);
            let d = (at(4) - at(2)).normalize_or(DVec2::X);
            (at(0) - (at(2) + at(4)) / 2.0).dot(d)
        }))
    };
    Some(vec![Kind::Numeric { params, f: kind }])
}

/// The side an Equidistant of two lines has in the sketch as it stands.
pub(super) fn equidistant_side(m: &Model, p: &Ref, a: &Ref, b: &Ref) -> i8 {
    let (Some(p), Some(s), Some(t)) = (m.point(p), m.line(a), m.line(b)) else {
        return 1;
    };
    let off = |(s, e): (Point, Point)| (m.at(e) - m.at(s)).perp_dot(m.at(p) - m.at(s));
    if off(s) * off(t) < 0.0 {
        -1
    } else {
        1
    }
}
