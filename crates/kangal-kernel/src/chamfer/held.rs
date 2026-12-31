// SPDX-License-Identifier: AGPL-3.0-or-later
//! A chamfer that ends exactly on the far edge of a face too narrow for it
//! (docs/design/pattern-copies.md, section "A chamfer that ends on an edge").
//!
//! Section at a place of the edge: `w` is the way across the narrow face to
//! its far edge, `a` the length asked for there, `b` the one on the other
//! face. Where `w < a` the chamfer line is the far edge itself, and on the
//! other face it stays at `b` or goes to `b w / a`, which keeps the angle.
//! Where `w` changes along the edge the chamfer is made in stretches, parted
//! where `w = a`.

use super::poly::{convex_polyhedron, HalfSpace};
use super::*;
use crate::boolean::Operand;
use crate::bspline::{BsplineCurve, Coupling};
use crate::loft::{loft, LoftSection, LoftSpec};

/// What stays when the length on the narrow face cannot be had.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold {
    /// The length on the other face; the angle changes.
    OtherLength,
    /// The angle; the length on the other face changes.
    Angle,
}

/// A stretch of the chamfer from `s0` to `s1` along the edge, with the
/// lengths on the two faces at its ends.
struct Stretch {
    s: [f64; 2],
    lengths: [[f64; 2]; 2],
}

/// The place of the edge the chamfer is made on.
struct Ground {
    p: DVec3,
    t: DVec3,
    /// The ways into the two faces, and out of the solid between them.
    into: [DVec3; 2],
    out: DVec3,
    length: f64,
}

impl Ground {
    fn at(&self, s: f64) -> DVec3 {
        self.p + self.t * s
    }
}

/// How wide face `f` is square to the edge at its two ends: up to the one
/// straight edge that faces the whole of it.
fn width(solid: &Solid, f: FaceId, edge: EdgeId, g: &Ground, u: DVec3) -> Option<[f64; 2]> {
    let mut lines = Vec::new();
    for ce in solid.faces[f].loops.iter().flatten() {
        let e = &solid.edges[ce.edge];
        if ce.edge == edge {
            continue;
        }
        if !matches!(e.curve, Curve::Line(_)) {
            return None;
        }
        let flat = |v: usize| {
            let d = solid.vertices[v] - g.p;
            DVec2::new(d.dot(g.t), d.dot(u))
        };
        lines.push((flat(e.start), flat(e.end)));
    }
    let across = |(a, b): (DVec2, DVec2), s: f64| {
        let d = b - a;
        (d.x.abs() > tol::LINEAR).then(|| a.y + (s - a.x) * d.y / d.x)
    };
    let covers = |(a, b): (DVec2, DVec2), s: f64| a.x.min(b.x) <= s && s <= a.x.max(b.x);
    let nearest = |s: f64| {
        (0..lines.len())
            .filter(|&k| covers(lines[k], s))
            .filter_map(|k| Some((k, across(lines[k], s).filter(|w| *w > tol::LINEAR)?)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|k| k.0)
    };
    // The same edge faces the whole of the chamfered one.
    let far = nearest(0.5 * g.length)?;
    let all = (1..20).all(|k| nearest(g.length * f64::from(k) / 20.0) == Some(far));
    if !all {
        return None;
    }
    let (w0, w1) = (across(lines[far], 0.0)?, across(lines[far], g.length)?);
    (w0.min(w1) > 10.0 * tol::LINEAR).then_some([w0, w1])
}

/// Are the ends of the edge on planes square to it?
fn square_ends(solid: &Solid, el: &Element, t: DVec3) -> bool {
    let e = &solid.edges[el.edge];
    [e.start, e.end].into_iter().all(|v| {
        solid.faces.iter().enumerate().all(|(f, face)| {
            let mut at = face.loops.iter().flatten().map(|ce| &solid.edges[ce.edge]);
            el.faces.contains(&f)
                || !at.any(|e| e.start == v || e.end == v)
                || matches!(&face.surface, Surface::Plane(p) if p.normal().cross(t).length() < 1e-9)
        })
    })
}

/// The stretches of a chamfer whose narrow face `k` is `w` wide at the ends.
fn stretches(w: [f64; 2], k: usize, lengths: [f64; 2], length: f64, hold: Hold) -> Vec<Stretch> {
    let (a, b) = (lengths[k], lengths[1 - k]);
    let at = |w: f64| {
        let w = w.min(a);
        let other = match hold {
            Hold::OtherLength => b,
            Hold::Angle => b * w / a,
        };
        if k == 0 {
            [w, other]
        } else {
            [other, w]
        }
    };
    let mut s = vec![0.0, length];
    if (w[0] - a) * (w[1] - a) < 0.0 {
        let part = length * (a - w[0]) / (w[1] - w[0]);
        if part > 10.0 * tol::LINEAR && length - part > 10.0 * tol::LINEAR {
            s.insert(1, part);
        }
    }
    let wide = |s: f64| w[0] + (w[1] - w[0]) * s / length;
    s.windows(2)
        .map(|s| Stretch {
            s: [s[0], s[1]],
            lengths: [at(wide(s[0])), at(wide(s[1]))],
        })
        .collect()
}

/// The solid to take away for one stretch, and the face of it that becomes
/// the chamfer.
fn wedge(g: &Ground, x: &Stretch) -> Option<(Solid, FaceId)> {
    let m = 0.5 * x.lengths.iter().flatten().copied().fold(0.0, f64::max);
    let corners: [[DVec3; 3]; 2] = [0, 1].map(|end| {
        let p = g.at(x.s[end]);
        let [a, b] = x.lengths[end];
        [p + g.into[0] * a, p + g.into[1] * b, p + g.out * m]
    });
    let [[a0, b0, q0], [a1, b1, q1]] = corners;
    // The four corners of the chamfer lie in one plane when both its lines
    // run alike; else its face is ruled between them.
    let n = (b0 - a0).cross(a1 - a0).normalize_or_zero();
    let flat = n.dot(b1 - a0).abs() <= 0.1 * tol::LINEAR;
    let same = (0..2).all(|k| (x.lengths[0][k] - x.lengths[1][k]).abs() <= tol::LINEAR);
    let solid = if flat {
        // Runs out to the same point outside, or beside itself all along.
        let q1 = if same {
            q1
        } else {
            let part = x.lengths[1][0] / x.lengths[0][0];
            g.at(x.s[1]) + g.out * m * part
        };
        let inside = (a0 + b0 + q0 + a1 + b1 + q1) / 6.0;
        let side = |p: DVec3, q: DVec3, r: DVec3| {
            let n = (q - p).cross(r - p).normalize();
            HalfSpace::through(p, if n.dot(inside - p) > 0.0 { -n } else { n })
        };
        let planes = [
            side(a0, b0, a1),
            side(b0, q0, b1),
            side(q0, a0, q1),
            HalfSpace::through(a0, -g.t),
            HalfSpace::through(a1, g.t),
        ];
        let size = g.length + 10.0 * m;
        convex_polyhedron(&planes, inside, size)?.0
    } else {
        let line = |a, b| BsplineCurve::line_segment(a, b, 0.0, 1.0).ok();
        let section = |[a, b, q]: [DVec3; 3]| {
            let curves = [line(a, b)?, line(b, q)?, line(q, a)?];
            Some(LoftSection::new(curves.to_vec()))
        };
        let sections = [section(corners[0])?, section(corners[1])?];
        loft(&sections, &LoftSpec::new(Coupling::Vertex))
            .ok()?
            .solid
    };
    let on_face = |f: &FaceId| {
        let ends = solid.faces[*f].loops.iter().flatten().map(|ce| ce.edge);
        let near: Vec<DVec3> = ends
            .flat_map(|e| [solid.edges[e].start, solid.edges[e].end])
            .map(|v| solid.vertices[v])
            .collect();
        [a0, b0, a1, b1]
            .iter()
            .all(|p| near.iter().any(|q| q.distance(*p) <= 10.0 * tol::LINEAR))
    };
    let chamfer = (0..solid.faces.len()).find(on_face)?;
    Some((solid, chamfer))
}

/// The chamfer of the one edge `e` of `solid`, held at the far edge of the
/// face that is too narrow. `None`: this is no such case, or it cannot be
/// made that way.
pub(super) fn held(
    solid: &Solid,
    e: EdgeId,
    spec: &ChamferSpec,
    hold: Hold,
) -> Option<(Solid, Vec<ChamferFace>)> {
    let mut elems = [element(solid, e).ok()?];
    sides(&mut elems, &[], spec).ok()?;
    lengths(solid, &mut elems, spec).ok()?;
    let [el] = &elems;
    let Path::Line { p0, p1, t } = el.path else {
        return None;
    };
    let plane = |f: FaceId| matches!(solid.faces[f].surface, Surface::Plane(_));
    if !el.convex || !el.faces.into_iter().all(plane) || !square_ends(solid, el, t) {
        return None;
    }
    let (na, ua) = local(solid, el.faces[0], false, p0, t);
    let (nb, ub) = local(solid, el.faces[1], true, p0, t);
    let g = Ground {
        p: p0,
        t,
        into: [ua, ub],
        out: (na + nb).normalize(),
        length: p0.distance(p1),
    };
    let narrow = |k: usize| {
        let w = width(solid, el.faces[k], e, &g, g.into[k])?;
        (w[0].min(w[1]) < el.lengths[k] + tol::LINEAR).then_some((k, w))
    };
    // One narrow face; two would leave nothing between them to hold.
    let (k, w) = match (narrow(0), narrow(1)) {
        (Some(one), None) | (None, Some(one)) => one,
        _ => return None,
    };
    let mut current = solid.clone();
    let mut faces: Vec<ChamferFace> = (0..solid.faces.len())
        .map(|face| ChamferFace::Input {
            face,
            modified: false,
        })
        .collect();
    for x in stretches(w, k, el.lengths, g.length, hold) {
        let (tool, chamfer) = wedge(&g, &x)?;
        let BooleanResult::Solid { solid: s, history } = subtract(&current, &tool).ok()? else {
            return None;
        };
        faces = history
            .faces
            .iter()
            .map(|o| match o.source.operand {
                Operand::A => {
                    let mut from = faces.get(o.source.face)?.clone();
                    if let ChamferFace::Input { modified, .. } = &mut from {
                        *modified |= o.split;
                    }
                    Some(from)
                }
                Operand::B if o.source.face == chamfer => Some(ChamferFace::Chamfer {
                    edge: e,
                    merged: Vec::new(),
                }),
                // The tool reached what it must not touch.
                Operand::B => None,
            })
            .collect::<Option<_>>()?;
        current = s;
    }
    check_solid(&current).ok()?;
    Some((current, faces))
}

#[cfg(test)]
mod tests {
    use super::super::tests::{bx, close, edge, valid};
    use super::*;
    use crate::boolean::unite;

    /// A step 3 wide and 10 high along x, 100 long, before a block of 20.
    fn step() -> (Solid, EdgeId) {
        let low = bx([0.0; 3], [100.0, 20.0, 10.0]);
        let high = bx([0.0, 3.0, 10.0], [100.0, 17.0, 10.0]);
        let r = unite(&low, &high).unwrap();
        let s = r.solid().unwrap().clone();
        let e = edge(&s, [0.0, 0.0, 10.0], [100.0, 0.0, 10.0]);
        (s, e)
    }

    const WHOLE: f64 = 100.0 * (20.0 * 10.0 + 17.0 * 10.0);

    #[test]
    fn a_chamfer_wider_than_its_step_ends_on_the_far_edge() {
        let (s, e) = step();
        let five = ChamferSpec::symmetric(5.0);
        assert!(matches!(
            chamfer(&s, &[e], &five),
            Err(ChamferError::DoesNotFit { .. })
        ));
        for (hold, off) in [(Hold::OtherLength, 750.0), (Hold::Angle, 450.0)] {
            let r = chamfer(&s, &[e], &five.with_hold(Some(hold))).unwrap();
            close(valid(&r), WHOLE - off, 1e-9);
        }
    }

    #[test]
    fn a_step_that_widens_is_parted_where_the_chamfer_fits() {
        let parts = stretches([2.0, 6.0], 0, [5.0, 5.0], 100.0, Hold::OtherLength);
        assert_eq!(parts.len(), 2);
        assert!((parts[0].s[1] - 75.0).abs() < 1e-9);
        // Each stretch takes half the product of its lengths, evenly changed.
        let off: f64 = parts
            .iter()
            .map(|x| {
                let of = |k: usize| 0.5 * x.lengths[k][0] * x.lengths[k][1];
                0.5 * (of(0) + of(1)) * (x.s[1] - x.s[0])
            })
            .sum();
        assert!((off - 968.75).abs() < 1e-9);
    }
}
