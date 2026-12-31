// SPDX-License-Identifier: AGPL-3.0-or-later
//! The pairs of faces of two bodies that touch or nearly touch
//! (docs/design/connections.md, "Contacts").

use crate::body::{box_gap, Body};
use crate::region::{flat_loops, Region, SEGMENTS};
use crate::sampled;
use crate::thread::{self, Thread};
use glam::{DVec2, DVec3};
use kangal_geom::brep::{Face, FaceId};
use kangal_geom::curve::Curve;
use kangal_geom::surface::{Cylinder, Surface};
use kangal_geom::uv::{loop_uv, sample_edge};
use serde::Serialize;
use std::f64::consts::TAU;

/// Two faces look at each other when the cosine between their outward
/// normals is below this (30 degrees).
pub(crate) const FACING: f64 = -0.866;

/// Common areas below this part of the smaller face come from the sampling
/// of circles that nearly coincide.
const NOISE: f64 = 2e-4;

/// A gap may change by this part of the tolerance over a pair of faces and
/// still be taken as even.
const EVEN: f64 = 0.05;

/// The gap between two faces over their common area, mm: below zero where
/// they are in each other.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Gap {
    pub min: f64,
    pub max: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub enum ContactKind {
    /// Two flat faces; `normal` points out of the first body.
    PlaneOnPlane { normal: DVec3 },
    /// Two cylinders about one axis. The pin is on the first body when
    /// `pin_first`.
    CylinderInHole {
        origin: DVec3,
        axis: DVec3,
        pin_diameter: f64,
        hole_diameter: f64,
        pin_first: bool,
    },
    /// Any other pair, and flat or round ones that are not aligned.
    General {
        /// The faces come together only along a line or at a point: a shaft
        /// on a plate, a ball in a larger socket. The area is then that
        /// within the tolerance and shrinks with it.
        line_or_point: bool,
    },
}

/// Two faces of different bodies that touch or nearly touch.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Contact {
    /// The bodies, `bodies[0] < bodies[1]`, and the face of each.
    pub bodies: [usize; 2],
    pub faces: [FaceId; 2],
    pub kind: ContactKind,
    /// The area over which the faces are within the tolerance, mm².
    pub area: f64,
    /// The area is a closed form (flat and round faces bounded by lines and
    /// circles; where arcs cross, right to about 1e-4 of their radius
    /// squared). Otherwise it is sampled, right to a few percent.
    pub closed_form: bool,
    pub gap: Gap,
    /// The middle of the common area; on the axis for a pin in a hole.
    pub centre: DVec3,
    /// The bolt this contact belongs to: under its head or nut, or between
    /// its shank and a hole.
    pub bolt: Option<usize>,
    /// The bolts that press these two faces together.
    pub held_by: Vec<usize>,
}

impl Contact {
    fn new(kind: ContactKind, area: f64, closed_form: bool, gap: Gap, centre: DVec3) -> Contact {
        Contact {
            bodies: [0, 0],
            faces: [0, 0],
            kind,
            area,
            closed_form,
            gap,
            centre,
            bolt: None,
            held_by: Vec::new(),
        }
    }

    /// The face of `body`, when it is one of the two.
    pub fn face_of(&self, body: usize) -> Option<FaceId> {
        let k = self.bodies.iter().position(|&b| b == body)?;
        Some(self.faces[k])
    }

    /// The other body and its face.
    pub fn other(&self, body: usize) -> Option<(usize, FaceId)> {
        let k = self.bodies.iter().position(|&b| b == body)?;
        Some((self.bodies[1 - k], self.faces[1 - k]))
    }

    /// The outward normal of `body` where two flat faces touch.
    pub(crate) fn normal_of(&self, body: usize) -> Option<DVec3> {
        let ContactKind::PlaneOnPlane { normal } = self.kind else {
            return None;
        };
        Some(if self.bodies[0] == body {
            normal
        } else {
            -normal
        })
    }
}

/// The contacts between bodies `a` and `b`.
pub(crate) fn between(bodies: &[Body], a: usize, b: usize, tol: f64) -> Vec<Contact> {
    let (x, y) = (&bodies[a], &bodies[b]);
    let (Some(bx), Some(by)) = (x.bounds, y.bounds) else {
        return Vec::new();
    };
    let near = |s: &Body, o| -> Vec<FaceId> {
        (0..s.boxes.len())
            .filter(|&f| s.boxes[f].is_some_and(|q| box_gap(&q, &o) <= tol))
            .collect()
    };
    let (fx, fy) = (near(x, by), near(y, bx));
    let thread = thread::between(x, y, tol);
    let mut out = Vec::new();
    for &i in &fx {
        for &j in &fy {
            if kangal_geom::interrupt::stopped() {
                return Vec::new();
            }
            let (Some(p), Some(q)) = (&x.boxes[i], &y.boxes[j]) else {
                continue;
            };
            if box_gap(p, q) > tol {
                continue;
            }
            if let Some(c) = faces(x, i, y, j, thread.as_ref(), tol) {
                out.push(Contact {
                    bodies: [a, b],
                    faces: [i, j],
                    ..c
                });
            }
        }
    }
    out
}

/// What the shapes of two faces say before anything is measured.
enum Verdict {
    /// They cannot face each other within the tolerance.
    Never,
    Is(Contact),
    /// To be sampled.
    Look,
}

fn faces(
    x: &Body,
    i: FaceId,
    y: &Body,
    j: FaceId,
    thread: Option<&Thread>,
    tol: f64,
) -> Option<Contact> {
    let (f, g) = (&x.solid.faces[i], &y.solid.faces[j]);
    let verdict = match (&f.surface, &g.surface) {
        (Surface::Plane(_), Surface::Plane(_)) => planes(x, i, y, j, tol),
        (Surface::Cylinder(c), Surface::Cylinder(d)) => cylinders(x, i, c, y, j, d, tol),
        (Surface::Plane(_), Surface::Cylinder(c)) => plane_cylinder(f, c),
        (Surface::Cylinder(c), Surface::Plane(_)) => plane_cylinder(g, c),
        _ => Verdict::Look,
    };
    let c = match verdict {
        Verdict::Never => None,
        Verdict::Is(c) => Some(c),
        Verdict::Look if thread.is_some_and(|t| t.has(x, i) || t.has(y, j)) => None,
        Verdict::Look => sampled::contact(x, i, y, j, tol),
    }?;
    (c.area > NOISE * x.face_area(i).min(y.face_area(j))).then_some(c)
}

fn plane_cylinder(plane: &Face, c: &Cylinder) -> Verdict {
    // The cylinder's normals are square to its axis.
    let along = plane.normal(DVec2::ZERO).dot(c.frame.z).abs();
    if (1.0 - along * along).max(0.0).sqrt() < -FACING {
        Verdict::Never
    } else {
        Verdict::Look
    }
}

fn planes(x: &Body, i: FaceId, y: &Body, j: FaceId, tol: f64) -> Verdict {
    let (f, g) = (&x.solid.faces[i], &y.solid.faces[j]);
    let (Surface::Plane(p), Surface::Plane(q)) = (&f.surface, &g.surface) else {
        return Verdict::Look;
    };
    let (n, m) = (f.normal(DVec2::ZERO), g.normal(DVec2::ZERO));
    if n.dot(m) > FACING {
        return Verdict::Never;
    }
    let (Some(bx), Some(by)) = (&x.boxes[i], &y.boxes[j]) else {
        return Verdict::Never;
    };
    // Over the part where the faces can meet, how much the gap changes.
    let reach = (bx.1.min(by.1) - bx.0.max(by.0)).max(DVec3::ZERO).length() + tol;
    let tilt = n.cross(m).length() * reach;
    if tilt > EVEN * tol {
        return Verdict::Look;
    }
    let flat = |s: DVec3| DVec2::new((s - p.origin).dot(p.x), (s - p.origin).dot(p.y));
    let (la, pa) = flat_loops(&x.solid, f, flat);
    let (lb, pb) = flat_loops(&y.solid, g, flat);
    let common = Region::new(&la).common(&Region::new(&lb));
    if common.area <= 0.0 {
        return Verdict::Never;
    }
    let at = p.origin + p.x * common.centre.x + p.y * common.centre.y;
    // From the first plane along its normal to the second.
    let gap = (q.origin - at).dot(m) / n.dot(m);
    if gap.abs() > tol {
        return Verdict::Never;
    }
    Verdict::Is(Contact::new(
        ContactKind::PlaneOnPlane { normal: n },
        common.area,
        pa && pb,
        Gap {
            min: gap - tilt / 2.0,
            max: gap + tilt / 2.0,
        },
        at,
    ))
}

/// The most whole turns one face lies from another; loops go round once.
const TURNS: f64 = 16.0;

/// By how many times `whole` the span `b` has to be moved to meet the span
/// `a`. `None` for a cylinder without a radius or without a size.
fn turns(a: [f64; 2], b: [f64; 2], whole: f64) -> Option<std::ops::RangeInclusive<i32>> {
    let first = ((a[0] - b[1]) / whole).floor();
    let last = ((a[1] - b[0]) / whole).ceil();
    let near = |t: f64| t.abs() <= TURNS;
    (whole > 0.0 && near(first) && near(last)).then_some(first as i32..=last as i32)
}

fn cylinders(
    x: &Body,
    i: FaceId,
    c: &Cylinder,
    y: &Body,
    j: FaceId,
    d: &Cylinder,
    tol: f64,
) -> Verdict {
    let (f, g) = (&x.solid.faces[i], &y.solid.faces[j]);
    let (Some(bx), Some(by)) = (&x.boxes[i], &y.boxes[j]) else {
        return Verdict::Never;
    };
    let near = (bx.0.max(by.0) + bx.1.min(by.1)) / 2.0;
    let reach = (bx.1.min(by.1) - bx.0.max(by.0)).max(DVec3::ZERO).length();
    let sine = c.frame.z.cross(d.frame.z).length();
    // The two axes where the faces meet.
    let on = |a: &Cylinder| a.frame.origin + a.frame.z * (near - a.frame.origin).dot(a.frame.z);
    let off = on(c).distance(on(d));
    let tilt = sine * reach;
    let aligned = tilt <= EVEN * tol;
    if f.reversed == g.reversed {
        // Two pins or two holes on one axis never face each other.
        return if f.reversed || (aligned && off < c.radius.min(d.radius)) {
            Verdict::Never
        } else {
            Verdict::Look
        };
    }
    let pin_first = !f.reversed;
    let (pin, hole) = if pin_first { (c, d) } else { (d, c) };
    let clearance = hole.radius - pin.radius;
    // A pin smaller by more than the tolerance touches at most on a side.
    if clearance - off > tol || clearance + off < -tol {
        return Verdict::Never;
    }
    if !aligned || clearance + off > tol || clearance - off < -tol {
        return Verdict::Look;
    }
    let ((Some(la), pa), (Some(lb), pb)) = (unrolled(x, i), unrolled(y, j)) else {
        return Verdict::Look;
    };
    // The second face in the parameters of the first.
    let same = if c.frame.z.dot(d.frame.z) >= 0.0 {
        1.0
    } else {
        -1.0
    };
    let turn = d.frame.x.dot(c.frame.y).atan2(d.frame.x.dot(c.frame.x));
    let rise = (d.frame.origin - c.frame.origin).dot(c.frame.z);
    let r = pin.radius;
    let region = |loops: &[Vec<DVec2>], to: &dyn Fn(DVec2) -> DVec2| {
        let l: Vec<Vec<DVec2>> = loops
            .iter()
            .map(|l| l.iter().map(|&q| to(q)).collect())
            .collect();
        Region::new(&l)
    };
    let ra = region(&la, &|q| DVec2::new(r * q.x, q.y));
    let rb = region(&lb, &|q| {
        DVec2::new(r * (turn + same * q.x), rise + same * q.y)
    });
    // A face covers each place around once, so the copies of the second one
    // turned by whole turns add up to what they share.
    let whole = TAU * r;
    let Some(turns) = turns([ra.lo.x, ra.hi.x], [rb.lo.x, rb.hi.x], whole) else {
        return Verdict::Never;
    };
    let (mut area, mut height) = (0.0, 0.0);
    for k in turns {
        let m = ra.common(&rb.moved(DVec2::new(f64::from(k) * whole, 0.0)));
        area += m.area;
        height += m.area * m.centre.y;
    }
    if area <= 0.0 {
        return Verdict::Never;
    }
    let spread = off + tilt / 2.0;
    Verdict::Is(Contact::new(
        ContactKind::CylinderInHole {
            origin: on(pin),
            axis: pin.frame.z,
            pin_diameter: 2.0 * pin.radius,
            hole_diameter: 2.0 * hole.radius,
            pin_first,
        },
        area,
        pa && pb,
        Gap {
            min: clearance - spread,
            max: clearance + spread,
        },
        c.frame.origin + c.frame.z * (height / area),
    ))
}

/// The boundary of a cylinder face in its parameters (angle, height), and
/// whether it has only lines and circles.
fn unrolled(b: &Body, f: FaceId) -> (Option<Vec<Vec<DVec2>>>, bool) {
    let face = &b.solid.faces[f];
    let mut samples: Vec<Vec<DVec3>> = vec![Vec::new(); b.solid.edges.len()];
    let mut plain = true;
    for ce in face.loops.iter().flatten() {
        let e = &b.solid.edges[ce.edge];
        plain &= matches!(e.curve, Curve::Line(_) | Curve::Circle(_));
        if samples[ce.edge].is_empty() {
            samples[ce.edge] = sample_edge(&b.solid, e, SEGMENTS);
        }
    }
    let loops = face
        .loops
        .iter()
        .map(|l| {
            let uv = loop_uv(face, l, &samples).ok()?;
            Some(uv.iter().map(|q| q.uv).collect())
        })
        .collect();
    (loops, plain)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_span_meets_another_within_a_few_turns() {
        assert_eq!(turns([0.0, 6.0], [7.0, 9.0], 6.0), Some(-2..=0));
    }

    /// A cylinder of radius zero is not compared for ever.
    #[test]
    fn a_cylinder_without_a_size_has_no_turns() {
        for (a, whole) in [
            ([0.0, 0.0], 0.0),
            ([0.0, 1.0], 0.0),
            ([0.0, 1.0], f64::NAN),
            ([0.0, f64::INFINITY], 6.0),
            ([f64::NAN, 1.0], 6.0),
        ] {
            assert_eq!(turns(a, [0.0, 1.0], whole), None, "{a:?} {whole}");
        }
    }
}
