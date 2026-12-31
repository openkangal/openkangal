// SPDX-License-Identifier: AGPL-3.0-or-later
//! The solution a constraint starts on (sides, directions), and the value a new
//! dimension measures.

use super::equations::{side_of, sign};
use super::model::Model;
use super::{chain, circle_side, free_curve, pattern, symmetry};
use crate::sketch::{ConstraintKind, Measure, Ref, Sketch};
use glam::DVec2;
use kangal_solve::Along;

/// Fills in the branch of a new constraint (`side`, `reversed`, `ccw`) and the
/// values of a Fix from the sketch as it is now, so the solve keeps the shape
/// the user sees.
pub fn on_current_branch(sketch: &Sketch, kind: ConstraintKind) -> ConstraintKind {
    use ConstraintKind::*;
    let m = Model::new(sketch);
    let dir = |r: &Ref| m.direction(r).map(|(a, b)| m.at(b) - m.at(a));
    match kind {
        Parallel { a, b, .. } => {
            let reversed = match (dir(&a), dir(&b)) {
                (Some(u), Some(v)) => u.dot(v) < 0.0,
                _ => false,
            };
            Parallel { a, b, reversed }
        }
        Perpendicular { a, b, .. } => {
            let ccw = match (dir(&a), dir(&b)) {
                (Some(u), Some(v)) => u.perp_dot(v) >= 0.0,
                _ => true,
            };
            Perpendicular { a, b, ccw }
        }
        Tangent { a, b, .. } => {
            let (a, b) = crate::spline::tangency_at_ends(sketch, a, b);
            let ellipse_of = |r: &Ref| {
                let e = m.ellipse(r)?;
                kangal_kernel::profile::EllipseFrame::new(
                    m.at(e.center),
                    m.at(e.major) - m.at(e.center),
                    m.sys.value(e.minor),
                )
            };
            let ellipse = match (ellipse_of(&a), ellipse_of(&b)) {
                (Some(f), None) => Some((f, b)),
                (None, Some(f)) => Some((f, a)),
                _ => None,
            };
            if let Some((f, other)) = ellipse {
                let side = if let Some((s, e)) = m.line(&other) {
                    sign(side_of(f.center, m.at(s), m.at(e))) as i8
                } else if let Some((c, r)) = m.circle(&other) {
                    // Outside each other when the circle's centre is
                    // farther from the ellipse than its radius and outside
                    // it.
                    let (c, r) = (m.at(c), m.sys.value(r));
                    if f.level(c) > 1.0 && f.nearest(c).distance(c) >= r * (1.0 - 1e-9) {
                        1
                    } else {
                        -1
                    }
                } else {
                    1
                };
                return Tangent { a, b, side };
            }
            let side = if let (Some((s, e)), Some((c, _))) = (m.line(&a), m.circle(&b)) {
                sign(side_of(m.at(c), m.at(s), m.at(e))) as i8
            } else if let (Some((c, _)), Some((s, e))) = (m.circle(&a), m.line(&b)) {
                sign(side_of(m.at(c), m.at(s), m.at(e))) as i8
            } else if let (Some((c1, r1)), Some((c2, r2))) = (m.circle(&a), m.circle(&b)) {
                let (r1, r2) = (m.sys.value(r1), m.sys.value(r2));
                let d = m.at(c1).distance(m.at(c2));
                if d >= r1.max(r2) {
                    1
                } else if r1 >= r2 {
                    -1
                } else {
                    -2
                }
            } else {
                1
            };
            Tangent { a, b, side }
        }
        Equidistant { point, a, b, .. } => {
            let side = symmetry::equidistant_side(&m, &point, &a, &b);
            Equidistant { point, a, b, side }
        }
        Focus {
            point,
            ellipse,
            second,
        } => {
            let second = super::focus::second(sketch, &point, &ellipse).unwrap_or(second);
            Focus {
                point,
                ellipse,
                second,
            }
        }
        Symmetric { a, b, axis, .. } => {
            let ccw = match (m.point(&a), m.point(&b), dir(&axis)) {
                (Some(p), Some(q), Some(u)) => u.perp_dot(m.at(q) - m.at(p)) >= 0.0,
                _ => true,
            };
            Symmetric { a, b, axis, ccw }
        }
        Fix { geom, .. } => {
            let values = m
                .all(&geom)
                .map(|u| u.iter().map(|&p| m.sys.value(p)).collect())
                .unwrap_or_default();
            Fix { geom, values }
        }
        FixTogether { elements, .. } => {
            let values = elements
                .iter()
                .map(|r| {
                    m.all(r)
                        .map(|u| u.iter().map(|&p| m.sys.value(p)).collect())
                        .unwrap_or_default()
                })
                .collect();
            FixTogether { elements, values }
        }
        Distance { a, b, value, .. } => {
            if let Some(side) = circle_side::branch(&m, &a, &b) {
                return Distance { a, b, value, side };
            }
            let side = match (m.point(&a), m.line(&b), m.line(&a), m.point(&b)) {
                (Some(p), Some((s, e)), _, _) | (_, _, Some((s, e)), Some(p)) => {
                    sign(side_of(m.at(p), m.at(s), m.at(e))) as i8
                }
                _ => match (m.line(&a), m.line(&b)) {
                    (Some((s, e)), Some((p, _))) => sign(side_of(m.at(p), m.at(s), m.at(e))) as i8,
                    _ => 1,
                },
            };
            Distance { a, b, value, side }
        }
        DirectedDistance {
            a, b, value, dir, ..
        } => {
            let now = match (m.point(&a), m.point(&b)) {
                (Some(p), Some(q)) => component(m.at(p) - m.at(q), dir),
                _ => 1.0,
            };
            DirectedDistance {
                a,
                b,
                value,
                side: if now < 0.0 { -1 } else { 1 },
                dir,
            }
        }
        other => other,
    }
}

pub(super) fn along(dir: Measure) -> Along {
    match dir {
        Measure::Horizontal => Along::Horizontal,
        Measure::Vertical => Along::Vertical,
    }
}

/// The part of `v` along the measure direction.
fn component(v: DVec2, dir: Measure) -> f64 {
    match dir {
        Measure::Horizontal => v.x,
        Measure::Vertical => v.y,
    }
}

/// The angle an arc around `c` spans from `s` counter-clockwise to `e`, in
/// (0, 2π].
pub fn sweep(c: DVec2, s: DVec2, e: DVec2) -> f64 {
    let (u, v) = (s - c, e - c);
    let a = u.perp_dot(v).atan2(u.dot(v));
    if a <= 0.0 {
        a + std::f64::consts::TAU
    } else {
        a
    }
}

/// The current value of a dimension as the geometry stands (for creating a
/// dimension that changes nothing).
pub fn measure(sketch: &Sketch, kind: &ConstraintKind) -> Option<f64> {
    use ConstraintKind::*;
    let m = Model::new(sketch);
    Some(match kind {
        Distance { a, b, .. } => {
            if let Some(v) = circle_side::measured(&m, a, b) {
                v
            } else if let (Some(p), Some(q)) = (m.point(a), m.point(b)) {
                m.at(p).distance(m.at(q))
            } else if let (Some(p), Some((s, e))) = (m.point(a), m.line(b)) {
                side_of(m.at(p), m.at(s), m.at(e)).abs()
            } else if let (Some((s, e)), Some(p)) = (m.line(a), m.point(b)) {
                side_of(m.at(p), m.at(s), m.at(e)).abs()
            } else {
                let ((s, e), (p, _)) = (m.line(a)?, m.line(b)?);
                side_of(m.at(p), m.at(s), m.at(e)).abs()
            }
        }
        DirectedDistance { a, b, dir, .. } => {
            component(m.at(m.point(a)?) - m.at(m.point(b)?), *dir).abs()
        }
        Length { line, .. } => {
            if let Some((c, s, e)) = m.arc(line) {
                let (c, s, e) = (m.at(c), m.at(s), m.at(e));
                return Some(s.distance(c) * sweep(c, s, e));
            }
            let (p, q) = m.line(line)?;
            m.at(p).distance(m.at(q))
        }
        ChainLength { elements, .. } => return chain::measured(sketch, elements),
        ArcAngle { arc, .. } => {
            let (c, s, e) = m.arc(arc)?;
            sweep(m.at(c), m.at(s), m.at(e))
        }
        SemiMajor { ellipse, .. } => {
            let e = m.ellipse(ellipse)?;
            m.at(e.major).distance(m.at(e.center))
        }
        SemiMinor { ellipse, .. } => m.sys.value(m.ellipse(ellipse)?.minor),
        Angle { a, b, .. } => {
            let ((a1, b1), (a2, b2)) = (m.direction(a)?, m.direction(b)?);
            let (u, v) = (m.at(b1) - m.at(a1), m.at(b2) - m.at(a2));
            u.perp_dot(v).atan2(u.dot(v))
        }
        Radius { circle, .. } => m.sys.value(m.circle(circle)?.1),
        Diameter { circle, .. } => 2.0 * m.sys.value(m.circle(circle)?.1),
        Offset { links, .. } => {
            // The first copy's distance from its source.
            let link = links.first()?;
            if let (Some((s, e)), Some((p, _))) = (m.line(&link.source), m.line(&link.copy)) {
                side_of(m.at(p), m.at(s), m.at(e)).abs()
            } else if m.spline(link.copy.element()?).is_some() {
                free_curve::offset_distance(sketch, link)?
            } else {
                let ((_, r0), (_, r)) = (m.circle(&link.source)?, m.circle(&link.copy)?);
                (m.sys.value(r) - m.sys.value(r0)).abs()
            }
        }
        Pattern { .. } => pattern::measured(sketch, kind)?,
        _ => return None,
    })
}
