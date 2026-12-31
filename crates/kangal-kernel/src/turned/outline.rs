// SPDX-License-Identifier: AGPL-3.0-or-later
//! The faces of a body that are turned about its axis, and the lines they make
//! in the plane of radius and height.

use super::line::Line;
use crate::brep::{Edge, Solid};
use crate::curve::Curve;
use crate::geom::{Frame, Mesh, Tri};
use crate::surface::Surface;
use crate::tol;
use glam::{DVec2, DVec3};
use std::f64::consts::{FRAC_PI_2, TAU};

/// Two axes this near are one (mm, and the sine between them).
const SAME: f64 = 0.1 * tol::LINEAR;
const TURNED: f64 = 1e-9;
/// Places an edge that is neither a circle round the axis nor a line in a
/// plane with it is looked at, and how far it has to stay within the others.
const LOOKS: usize = 32;
const WITHIN: f64 = 0.05;

/// The radius and the height of `p`.
pub(super) fn seen(axis: &Frame, p: DVec3) -> DVec2 {
    let l = axis.to_local(p);
    DVec2::new(l.x.hypot(l.y), l.z)
}

pub(super) fn is_axis(axis: &Frame, origin: DVec3, z: DVec3) -> bool {
    let off = origin - axis.origin;
    z.cross(axis.z).length() <= TURNED * z.length() && off.reject_from(axis.z).length() <= SAME
}

/// Whether `s` is turned about `axis`.
fn is_turned(s: &Surface, axis: &Frame) -> bool {
    match s {
        Surface::Plane(p) => p.normal().cross(axis.z).length() <= TURNED,
        Surface::Cylinder(c) => is_axis(axis, c.frame.origin, c.frame.z),
        Surface::Cone(c) => is_axis(axis, c.frame.origin, c.frame.z),
        Surface::Torus(t) => t.major > t.minor && is_axis(axis, t.frame.origin, t.frame.z),
        Surface::Sphere(s) => is_axis(axis, s.frame.origin, axis.z),
        _ => false,
    }
}

/// What an edge of a turned face is to the axis.
enum Role {
    /// A circle round it, or a piece of one.
    Round,
    /// In a plane with it.
    Beside,
    Other,
}

fn role(e: &Edge, axis: &Frame) -> Role {
    let in_plane =
        |n: DVec3, p: DVec3| n.dot(axis.z).abs() <= TURNED && n.dot(p - axis.origin).abs() <= SAME;
    match &e.curve {
        Curve::Circle(c) if is_axis(axis, c.center, c.normal()) => Role::Round,
        Curve::Circle(c) if in_plane(c.normal().normalize_or_zero(), c.center) => Role::Beside,
        Curve::Line(l) => {
            let n = l.dir.cross(axis.z).normalize_or_zero();
            if in_plane(n, l.origin) && (n != DVec3::ZERO || !is_axis(axis, l.origin, l.dir)) {
                Role::Beside
            } else {
                Role::Other
            }
        }
        _ => Role::Other,
    }
}

/// A face turned about the axis, or several that make the same line.
#[derive(Clone)]
pub(super) struct Round {
    pub line: Line,
    /// It goes all the way round, with no opening in it.
    pub whole: bool,
    /// The material is on the side against the normal of the line.
    pub outwards: bool,
    /// A point of it.
    pub beside: DVec3,
    /// The circles that bound it, and how far round each goes.
    pub circles: Vec<(DVec2, f64)>,
    /// Bounded by circles round the axis and lines beside it only.
    pub plain: bool,
}

impl Round {
    fn add(&mut self, circles: Vec<(DVec2, f64)>) {
        for (q, turn) in circles {
            let same = |c: &&mut (DVec2, f64)| c.0.distance(q) <= tol::LINEAR;
            match self.circles.iter_mut().find(same) {
                Some(c) => c.1 += turn,
                None => self.circles.push((q, turn)),
            }
        }
    }
}

/// The rounds of `solid` about `axis`, and its other faces in their order.
pub(super) fn rounds(solid: &Solid, mesh: &Mesh, axis: &Frame) -> (Vec<Round>, Vec<usize>) {
    let mut inside: Vec<Option<&Tri>> = vec![None; solid.faces.len()];
    for t in &mesh.tris {
        if let Some(first) = inside.get_mut(t.face as usize) {
            first.get_or_insert(t);
        }
    }
    let same = |x: &Line, y: &Line| {
        let far = |t: f64| {
            x.eval(t)
                .distance(y.eval(t))
                .min(x.eval(t).distance(y.eval(1.0 - t)))
        };
        [0.0, 0.3, 0.7, 1.0]
            .into_iter()
            .all(|t| far(t) <= tol::LINEAR)
    };
    let mut out: Vec<Round> = Vec::new();
    let mut rest = Vec::new();
    for (f, tri) in inside.into_iter().enumerate() {
        let found = tri.and_then(|t| round_of(solid, f, axis, t));
        let Some(mut new) = found else {
            rest.push(f);
            continue;
        };
        // The halves of a round made in halves are one.
        let known = out
            .iter_mut()
            .find(|r| same(&r.line, &new.line) && r.outwards == new.outwards);
        match known {
            Some(r) => {
                r.plain &= new.plain;
                r.add(std::mem::take(&mut new.circles));
            }
            None => out.push(new),
        }
    }
    for r in &mut out {
        r.whole = r.plain && r.circles.iter().all(|c| c.1 >= TAU - 1e-6);
    }
    (out, rest)
}

/// Face `f` as a round: every place of it has its radius and height on the
/// line, and every place of the line is one of the face. `None`: it is not
/// turned about `axis`, or how far it goes is not told by its circles.
/// `tri`: a triangle of it.
fn round_of(solid: &Solid, f: usize, axis: &Frame, tri: &Tri) -> Option<Round> {
    let face = &solid.faces[f];
    if !is_turned(&face.surface, axis) {
        return None;
    }
    let mut round = Round {
        line: Line::Straight {
            a: DVec2::ZERO,
            b: DVec2::ZERO,
        },
        whole: false,
        outwards: false,
        beside: (tri.p[0] + tri.p[1] + tri.p[2]) / 3.0,
        circles: Vec::new(),
        plain: true,
    };
    let mut ends: Vec<DVec2> = Vec::new();
    let mut others: Vec<DVec2> = Vec::new();
    for ce in face.loops.iter().flatten() {
        let e = &solid.edges[ce.edge];
        if e.seam {
            continue;
        }
        let at = |s: f64| seen(axis, e.eval(e.t0 + (e.t1 - e.t0) * s));
        match role(e, axis) {
            Role::Round => {
                ends.push(at(0.0));
                round.add(vec![(at(0.0), e.t1 - e.t0)]);
            }
            Role::Beside => {
                ends.extend([at(0.0), at(1.0)]);
                // Straight across the axis: nearer to it than its ends.
                if let Curve::Line(l) = &e.curve {
                    let t = (axis.origin - l.origin).dot(l.dir) / l.dir.length_squared();
                    if t > e.t0 && t < e.t1 {
                        ends.push(seen(axis, e.eval(t)));
                    }
                }
            }
            Role::Other => others.extend((0..=LOOKS).map(|k| at(k as f64 / LOOKS as f64))),
        }
    }
    round.plain = others.is_empty();
    round.line = line_of(&face.surface, axis, &round, &ends, &others)?;
    // From pole to pole with lines beside the axis: a slice of a ball.
    round.plain &= !round.circles.is_empty() || ends.is_empty();
    let middle = seen(axis, round.beside);
    let l = axis.to_local(round.beside);
    let way = DVec3::new(l.x, l.y, 0.0).normalize_or(DVec3::X);
    let normal = DVec3::new(
        tri.normal.dot(axis.x),
        tri.normal.dot(axis.y),
        tri.normal.dot(axis.z),
    );
    let out = DVec2::new(normal.dot(way), normal.z);
    round.outwards = round.line.normal(round.line.at_nearest(middle)).dot(out) > 0.0;
    Some(round)
}

fn line_of(
    surface: &Surface,
    axis: &Frame,
    round: &Round,
    ends: &[DVec2],
    others: &[DVec2],
) -> Option<Line> {
    let middle = seen(axis, round.beside);
    let span = |along: fn(DVec2) -> f64, points: &[DVec2]| {
        let all = points.iter().map(|p| along(*p));
        all.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
            (lo.min(v), hi.max(v))
        })
    };
    let within = |(lo, hi): (f64, f64), along: fn(DVec2) -> f64| {
        let (a, b) = span(along, others);
        others.is_empty() || a >= lo + WITHIN && b <= hi - WITHIN
    };
    let angle = |q: &DVec2, centre: DVec2| (*q - centre).to_angle();
    match surface {
        Surface::Plane(p) => {
            let z = axis.to_local(p.origin).z;
            let (lo, hi) = span(|q| q.x, ends);
            let goes_round = |r: f64| {
                let mut all = round.circles.iter();
                all.any(|c| (c.0.x - r).abs() <= SAME && c.1 >= TAU - 1e-9)
            };
            // One circle and nothing inside: a disc, down to the axis.
            let disc = hi - lo <= SAME && round.plain && goes_round(hi);
            let lo = if disc { 0.0 } else { lo };
            // With other edges in it a face may go nearer to the axis than its
            // circles tell, but for one all the way round.
            let told = round.plain || goes_round(lo);
            let (a, b) = (DVec2::new(lo, z), DVec2::new(hi, z));
            (told && hi > lo + SAME && within((lo, hi), |q| q.x)).then_some(Line::Straight { a, b })
        }
        Surface::Cylinder(_) | Surface::Cone(_) => {
            let (lo, hi) = span(|q| q.y, ends);
            let end = |z: f64| ends.iter().copied().find(|q| q.y == z);
            let (a, b) = (end(lo)?, end(hi)?);
            if hi - lo > SAME {
                return within((lo, hi), |q| q.y).then_some(Line::Straight { a, b });
            }
            // One circle: a cone down to its tip.
            let Surface::Cone(c) = surface else {
                return None;
            };
            let b = seen(axis, c.frame.origin + c.frame.z * c.apex_v());
            (round.plain && a.distance(b) > SAME).then_some(Line::Straight { a, b })
        }
        Surface::Torus(t) if round.plain => {
            let centre = DVec2::new(t.major, axis.to_local(t.frame.origin).z);
            arc(centre, t.minor, ends, middle)
        }
        Surface::Sphere(s) if round.plain => {
            let centre = DVec2::new(0.0, axis.to_local(s.frame.origin).z);
            let mut all: Vec<f64> = ends.iter().map(|q| angle(q, centre)).collect();
            if distinct(&mut all) >= 2 {
                return arc(centre, s.radius, ends, middle);
            }
            // One circle, or none: to the pole on the side of the face.
            let (lo, hi) = match all.first() {
                Some(v) if angle(&middle, centre) > *v => (*v, FRAC_PI_2),
                Some(v) => (-FRAC_PI_2, *v),
                None => (-FRAC_PI_2, FRAC_PI_2),
            };
            Some(Line::Arc {
                centre,
                radius: s.radius,
                from: lo,
                span: hi - lo,
            })
        }
        _ => None,
    }
}

/// Sorts angles and leaves one of each; how many there are.
fn distinct(angles: &mut Vec<f64>) -> usize {
    angles.sort_by(f64::total_cmp);
    angles.dedup_by(|a, b| (*a - *b).abs() <= 1e-9);
    if angles.len() > 1 && angles[0] + TAU - angles[angles.len() - 1] <= 1e-9 {
        angles.pop();
    }
    angles.len()
}

/// The arc between two `ends` that `middle` is on; a full turn without ends.
fn arc(centre: DVec2, radius: f64, ends: &[DVec2], middle: DVec2) -> Option<Line> {
    let mut all: Vec<f64> = ends.iter().map(|q| (*q - centre).to_angle()).collect();
    let (from, span) = match distinct(&mut all) {
        0 => (0.0, TAU),
        2 => {
            let at = (middle - centre).to_angle();
            let inner = at > all[0] && at < all[1];
            let span = all[1] - all[0];
            match inner {
                true => (all[0], span),
                false => (all[1], TAU - span),
            }
        }
        _ => return None,
    };
    Some(Line::Arc {
        centre,
        radius,
        from,
        span,
    })
}

/// The axis most faces of `solid` are turned about, planes aside.
pub(super) fn main_axis(solid: &Solid) -> Option<Frame> {
    let mut known: Vec<(Frame, usize)> = Vec::new();
    for f in &solid.faces {
        let frame = match &f.surface {
            Surface::Cylinder(c) => c.frame,
            Surface::Cone(c) => c.frame,
            Surface::Torus(t) => t.frame,
            _ => continue,
        };
        match known
            .iter_mut()
            .find(|k| is_axis(&k.0, frame.origin, frame.z))
        {
            Some(k) => k.1 += 1,
            None => known.push((frame, 1)),
        }
    }
    // Of several with as many the first.
    let most = known.iter().map(|k| k.1).max()?;
    known.into_iter().find(|k| k.1 == most).map(|k| k.0)
}
