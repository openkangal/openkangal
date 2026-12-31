// SPDX-License-Identifier: AGPL-3.0-or-later
//! The equations of each constraint kind (docs/design/solver.md §3).

use super::branch::along;
use super::joints::{ellipse_tangent, tangent_at_joint};
use super::model::Model;
use super::offset::offset_equations;
use super::rigid::rigid_equations;
use super::{chain, circle_side, free_curve, pattern, symmetry};
use crate::sketch::{ConstraintKind, Geom, Part, Ref};
use glam::DVec2;
use kangal_solve::{Affine, Kind, ParamId, Point};
use std::f64::consts::{FRAC_PI_2, PI};

pub(super) fn linear(terms: Vec<(ParamId, f64)>, constant: f64) -> Kind {
    Kind::Linear(Affine { terms, constant })
}

pub(super) fn equal(a: ParamId, b: ParamId) -> Kind {
    linear(vec![(a, 1.0), (b, -1.0)], 0.0)
}

/// Signed distance of `p` from the line `a → b` (positive on the left).
pub(super) fn side_of(p: DVec2, a: DVec2, b: DVec2) -> f64 {
    let e = b - a;
    e.perp_dot(p - a) / e.length().max(1e-300)
}

pub(super) fn sign(v: f64) -> f64 {
    if v < 0.0 {
        -1.0
    } else {
        1.0
    }
}

pub(super) fn equations(
    m: &mut Model,
    kind: &ConstraintKind,
    joint: Option<(Ref, Ref)>,
) -> Option<Vec<Kind>> {
    use ConstraintKind::*;
    let angle = |a: (Point, Point), b: (Point, Point), value: f64| Kind::Angle {
        a1: a.0,
        b1: a.1,
        a2: b.0,
        b2: b.1,
        angle: value,
    };
    Some(match kind {
        Coincident { a, b } => {
            if let (Some(p), Some(q)) = (m.point(a), m.point(b)) {
                vec![equal(p.0, q.0), equal(p.1, q.1)]
            } else {
                // A point on a curve, in either order.
                let (p, curve) = match (m.point(a), m.point(b)) {
                    (Some(p), None) => (p, b),
                    (None, Some(p)) => (p, a),
                    _ => return None,
                };
                if let Some(kinds) = free_curve::point_on(m, p, curve) {
                    kinds
                } else if let Some((s, e)) = m.line(curve) {
                    vec![Kind::PointLine {
                        p,
                        a: s,
                        b: e,
                        d: Affine::value(0.0),
                    }]
                } else if let Some(e) = m.ellipse(curve).filter(|_| curve.part == Part::Curve) {
                    vec![Kind::PointEllipse { p, e }]
                } else {
                    let (c, r) = m.circle(curve)?;
                    vec![Kind::Distance {
                        p,
                        q: c,
                        d: Affine::param(r),
                    }]
                }
            }
        }
        Horizontal { line } => {
            let (a, b) = m.direction(line)?;
            vec![equal(a.1, b.1)]
        }
        Vertical { line } => {
            let (a, b) = m.direction(line)?;
            vec![equal(a.0, b.0)]
        }
        Parallel { a, b, reversed } => {
            let target = if *reversed { PI } else { 0.0 };
            vec![angle(m.direction(a)?, m.direction(b)?, target)]
        }
        Perpendicular { a, b, ccw } => {
            let target = if *ccw { FRAC_PI_2 } else { -FRAC_PI_2 };
            vec![angle(m.direction(a)?, m.direction(b)?, target)]
        }
        Tangent { a, b, side } => {
            if let Some(kinds) = joint.and_then(|at| tangent_at_joint(m, a, b, *side, at)) {
                return Some(kinds);
            }
            if let Some(kinds) = free_curve::tangent(m, a, b) {
                return Some(kinds);
            }
            if m.ellipse(a).is_some() || m.ellipse(b).is_some() {
                return ellipse_tangent(m, a, b, *side);
            }
            let side = *side as f64;
            if let (Some((s, e)), Some((c, r))) = (m.line(a), m.circle(b)) {
                vec![Kind::PointLine {
                    p: c,
                    a: s,
                    b: e,
                    d: Affine {
                        terms: vec![(r, side)],
                        constant: 0.0,
                    },
                }]
            } else if let (Some((c, r)), Some((s, e))) = (m.circle(a), m.line(b)) {
                vec![Kind::PointLine {
                    p: c,
                    a: s,
                    b: e,
                    d: Affine {
                        terms: vec![(r, side)],
                        constant: 0.0,
                    },
                }]
            } else {
                let ((c1, r1), (c2, r2)) = (m.circle(a)?, m.circle(b)?);
                let terms = match side as i8 {
                    1 => vec![(r1, 1.0), (r2, 1.0)],
                    -1 => vec![(r1, 1.0), (r2, -1.0)],
                    _ => vec![(r2, 1.0), (r1, -1.0)],
                };
                vec![Kind::Distance {
                    p: c1,
                    q: c2,
                    d: Affine {
                        terms,
                        constant: 0.0,
                    },
                }]
            }
        }
        Concentric { a, b } => {
            let centre = |r: &Ref| {
                m.circle(r)
                    .map(|c| c.0)
                    .or_else(|| m.ellipse(r).map(|e| e.center))
                    .or_else(|| m.point(r))
            };
            let (p, q) = (centre(a)?, centre(b)?);
            vec![equal(p.0, q.0), equal(p.1, q.1)]
        }
        Equal { a, b } => {
            if let (Some((p1, q1)), Some((p2, q2))) = (m.line(a), m.line(b)) {
                vec![Kind::EqualDistance { p1, q1, p2, q2 }]
            } else if let (Some(e1), Some(e2)) = (m.ellipse(a), m.ellipse(b)) {
                // Two ellipses of one size: equal semi-axes (a mirrored
                // ellipse keeps its original's size).
                vec![
                    Kind::EqualDistance {
                        p1: e1.center,
                        q1: e1.major,
                        p2: e2.center,
                        q2: e2.major,
                    },
                    equal(e1.minor, e2.minor),
                ]
            } else {
                let ((_, r1), (_, r2)) = (m.circle(a)?, m.circle(b)?);
                vec![equal(r1, r2)]
            }
        }
        Midpoint { point, line } => {
            let p = m.point(point)?;
            let (a, b) = m.line(line)?;
            vec![
                linear(vec![(p.0, 2.0), (a.0, -1.0), (b.0, -1.0)], 0.0),
                linear(vec![(p.1, 2.0), (a.1, -1.0), (b.1, -1.0)], 0.0),
            ]
        }
        Symmetric { a, b, axis, ccw } => symmetry::equations(m, a, b, axis, *ccw)?,
        Equidistant { point, a, b, side } => symmetry::equidistant(m, point, a, b, *side)?,
        Focus {
            point,
            ellipse,
            second,
        } => super::focus::equations(m, point, ellipse, *second)?,
        // Made of the joint it holds at (`solve`).
        SameCurvature { .. } => return None,
        Fix { geom, values } => {
            let unknowns = m.all(geom)?;
            if unknowns.len() != values.len() {
                return None;
            }
            if unknowns.len() == 9 && geom.element().and_then(|id| m.ellipse_kind(id)) == Some(true)
            {
                // An elliptic arc: the ellipse and the start fixed, the end
                // kept on its old ray from the centre (its own equation
                // keeps it on the ellipse), as for an arc.
                let f: Vec<ParamId> = values.iter().map(|&v| m.sys.fixed(v)).collect();
                let u = unknowns;
                let mut eqs: Vec<Kind> = (0..7).map(|i| equal(u[i], f[i])).collect();
                eqs.push(Kind::PointLine {
                    p: (u[7], u[8]),
                    a: (f[0], f[1]),
                    b: (f[7], f[8]),
                    d: Affine::value(0.0),
                });
                return Some(eqs);
            }
            if geom.element().is_some_and(|id| m.infinite.contains(&id)) && unknowns.len() == 4 {
                // An infinite line has two freedoms: it passes through its
                // two old points.
                let f: Vec<ParamId> = values.iter().map(|&v| m.sys.fixed(v)).collect();
                let (a, b) = ((unknowns[0], unknowns[1]), (unknowns[2], unknowns[3]));
                return Some(
                    [(f[0], f[1]), (f[2], f[3])]
                        .into_iter()
                        .map(|p| Kind::PointLine {
                            p,
                            a,
                            b,
                            d: Affine::value(0.0),
                        })
                        .collect(),
                );
            }
            if unknowns.len() == 7 {
                // An arc has 5 degrees of freedom: fix the centre and start,
                // and keep the end on its old direction from the centre (the
                // arc's own equations do the rest; fixing all 7 values would
                // be redundant with them).
                let f: Vec<ParamId> = values.iter().map(|&v| m.sys.fixed(v)).collect();
                let u = unknowns;
                return Some(vec![
                    equal(u[0], f[0]),
                    equal(u[1], f[1]),
                    equal(u[3], f[3]),
                    equal(u[4], f[4]),
                    Kind::PointLine {
                        p: (u[5], u[6]),
                        a: (f[0], f[1]),
                        b: (f[5], f[6]),
                        d: Affine::value(0.0),
                    },
                ]);
            }
            unknowns
                .iter()
                .zip(values)
                .map(|(&u, &v)| {
                    let f = m.sys.fixed(v);
                    equal(u, f)
                })
                .collect()
        }
        Distance { a, b, value, side } => {
            if let Some(kind) = circle_side::equation(m, a, b, *value, *side) {
                vec![kind]
            } else if let (Some(p), Some(q)) = (m.point(a), m.point(b)) {
                vec![Kind::Distance {
                    p,
                    q,
                    d: Affine::value(*value),
                }]
            } else if let (Some(p), Some((s, e))) = (m.point(a), m.line(b)) {
                vec![Kind::PointLine {
                    p,
                    a: s,
                    b: e,
                    d: Affine::value(*side as f64 * value),
                }]
            } else if let (Some((s, e)), Some(p)) = (m.line(a), m.point(b)) {
                vec![Kind::PointLine {
                    p,
                    a: s,
                    b: e,
                    d: Affine::value(*side as f64 * value),
                }]
            } else {
                // Two lines: an offset between lines implies their parallelism:
                // both ends of b at that signed distance from a. With b an axis
                // its second point is a direction, so only its origin is held and the
                // command adds the parallelism.
                let ((s, e), (p, q)) = (m.line(a)?, m.line(b)?);
                let d = *side as f64 * value;
                let mut eqs = vec![Kind::PointLine {
                    p,
                    a: s,
                    b: e,
                    d: Affine::value(d),
                }];
                if matches!(b.geom, Geom::Element(_)) {
                    eqs.push(Kind::PointLine {
                        p: q,
                        a: s,
                        b: e,
                        d: Affine::value(d),
                    });
                }
                eqs
            }
        }
        DirectedDistance {
            a,
            b,
            value,
            side,
            dir,
        } => vec![Kind::DirectedDistance {
            p: m.point(a)?,
            q: m.point(b)?,
            along: along(*dir),
            d: Affine::value(*side as f64 * value),
        }],
        Length { line, value } => {
            // On an arc: its length along the curve.
            if let Some((center, start, end)) = m.arc(line) {
                return Some(vec![Kind::ArcLength {
                    center,
                    start,
                    end,
                    d: Affine::value(*value),
                }]);
            }
            let (p, q) = m.line(line)?;
            vec![Kind::Distance {
                p,
                q,
                d: Affine::value(*value),
            }]
        }
        Angle { a, b, value } => vec![angle(m.direction(a)?, m.direction(b)?, *value)],
        ChainLength { elements, value } => vec![chain::equation(m, elements, *value)?],
        ArcAngle { arc, value } => {
            let (c, s, e) = m.arc(arc)?;
            vec![angle((c, s), (c, e), *value)]
        }
        SemiMajor { ellipse, value } => {
            let e = m.ellipse(ellipse)?;
            vec![Kind::Distance {
                p: e.major,
                q: e.center,
                d: Affine::value(*value),
            }]
        }
        SemiMinor { ellipse, value } => {
            let e = m.ellipse(ellipse)?;
            vec![linear(vec![(e.minor, 1.0)], -value)]
        }
        Radius { circle, value } => {
            let (_, r) = m.circle(circle)?;
            vec![linear(vec![(r, 1.0)], -value)]
        }
        Diameter { circle, value } => {
            let (_, r) = m.circle(circle)?;
            vec![linear(vec![(r, 1.0)], -value / 2.0)]
        }
        Offset { links, value } => offset_equations(m, links, *value)?,
        Pattern {
            source,
            copies,
            layout,
        } => pattern::equations(m, source, copies, layout)?,
        FixTogether { elements, values } => rigid_equations(m, elements, values)?,
    })
}
