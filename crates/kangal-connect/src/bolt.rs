// SPDX-License-Identifier: AGPL-3.0-or-later
//! Finds bolts: a pin through holes of several bodies, with a head on one
//! side and a nut, a second head or a threaded hole on the other
//! (docs/design/connections.md, "Bolts").
//!
//! Everything is read from the shapes: threads modelled as plain cylinders,
//! holes with or without clearance, countersunk heads, washers. A nut or a
//! threaded hole is the last body on the shank, and it fits the shank
//! without clearance (or overlaps it: a hole drawn with the drill size).

use crate::bearing::outer_radius;
use crate::body::{box_gap, tri_area, Body, Bounds, Corners};
use crate::contact::{Contact, ContactKind};
use crate::round::{off_axis, Round, SAME_DIRECTION};
use glam::DVec3;
use kangal_geom::brep::FaceId;
use kangal_geom::bvh::Bvh;
use kangal_geom::surface::Surface;
use serde::Serialize;

/// The smallest hole for a shank, as a part of its radius (the drill size
/// of a coarse thread is about 0.8).
const TIGHTEST: f64 = 0.7;

/// The widest: this part of the radius and this much more, mm.
const WIDEST: f64 = 1.25;
const WIDER: f64 = 0.2;

/// Nuts and washers reach no farther from the axis than this many shank
/// radii.
const SMALL: f64 = 3.5;

/// Lengths along the axis below this are nothing, mm.
const SHORT: f64 = 1e-3;

/// How a bolt ends on the side away from its head.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum BoltEnd {
    /// A nut.
    Nut,
    /// The thread in the last part.
    ThreadedHole,
    /// A second head: a rivet.
    Head,
}

/// Where a head or a nut presses on a part, or a thread holds in it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Bearing {
    /// The bolt or the nut, and its faces.
    pub fastener: usize,
    pub fastener_faces: Vec<FaceId>,
    pub part: usize,
    pub part_faces: Vec<FaceId>,
    /// The bearing area, mm²; 0 for a thread.
    pub area: f64,
}

/// A bolt with what it holds together.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Bolt {
    /// The body with the shank.
    pub body: usize,
    /// The nuts: one, none, or two on a stud.
    pub nuts: Vec<usize>,
    pub end: BoltEnd,
    /// On the axis, where the head (or the first nut) presses; the axis
    /// runs from there to the other end.
    pub origin: DVec3,
    pub axis: DVec3,
    /// Of the shank over the clamped length, mm.
    pub diameter: f64,
    /// From the bearing face of the head to that of the nut, or to the face
    /// of the part with the thread, mm.
    pub clamped_length: f64,
    /// What is clamped, from the head on; washers too, a part with the
    /// thread not.
    pub clamped: Vec<usize>,
    pub head: Vec<Bearing>,
    pub far: Vec<Bearing>,
    /// The outer radius of the ring that presses at the head and at the
    /// other end, mm; of a threaded hole its radius.
    pub bearing: [f64; 2],
    /// Two bodies that follow each other on the shank without touching.
    pub open: Option<(usize, usize)>,
    /// The shapes leave no other reading; else it may be a shaft or a pin
    /// with a shoulder.
    pub sure: bool,
}

/// A hole around the shank.
#[derive(Clone, Debug)]
struct Member {
    body: usize,
    faces: Vec<FaceId>,
    span: [f64; 2],
    tight: bool,
}

/// A face of the bolt that presses on a part.
#[derive(Clone, Debug)]
struct Head {
    /// Where, along the axis.
    at: f64,
    /// +1 when the shank leaves it along the axis, -1 against it.
    side: f64,
    /// How far it reaches from the axis.
    outer: f64,
    /// Where the shank begins, from `at`.
    depth: f64,
    contacts: Vec<usize>,
}

struct Search<'a> {
    bodies: &'a [Body],
    contacts: &'a [Contact],
    /// The contacts of each body.
    of: Vec<Vec<usize>>,
    boxes: Vec<Bounds>,
    /// The body of each box.
    owner: Vec<usize>,
    tree: Bvh,
    tol: f64,
}

/// The bolts of the assembly. Marks the contacts that belong to one and
/// those held together by some.
pub(crate) fn find(bodies: &[Body], contacts: &mut [Contact], tol: f64) -> Vec<Bolt> {
    let mut out: Vec<Bolt> = Vec::new();
    {
        let mut of = vec![Vec::new(); bodies.len()];
        for (k, c) in contacts.iter().enumerate() {
            of[c.bodies[0]].push(k);
            of[c.bodies[1]].push(k);
        }
        let (owner, boxes): (Vec<usize>, Vec<Bounds>) = bodies
            .iter()
            .enumerate()
            .filter_map(|(i, b)| Some((i, b.bounds?)))
            .unzip();
        let s = Search {
            bodies,
            contacts,
            of,
            tree: Bvh::new(&boxes),
            boxes,
            owner,
            tol,
        };
        for body in (0..bodies.len()).filter(|&b| bodies[b].is_bolt != Some(false)) {
            let mut axes: Vec<&Round> = Vec::new();
            for r in bodies[body].rounds.iter().filter(|r| r.pin) {
                if !axes.iter().any(|a| coaxial(r, a.origin, a.dir)) {
                    axes.push(r);
                }
            }
            for a in axes {
                out.extend(s.on_axis(body, a.origin, a.dir));
            }
        }
    }
    for b in &mut out {
        let known = bodies[b.body].is_bolt == Some(true);
        b.sure |= known && b.open.is_none();
        b.bearing = [&b.head, &b.far].map(|at| outer_radius(bodies, at, b.origin, b.axis));
    }
    for (k, b) in out.iter().enumerate() {
        mark(b, k, contacts);
    }
    out
}

fn coaxial(r: &Round, origin: DVec3, dir: DVec3) -> bool {
    r.off(origin, dir).is_some_and(|o| o <= 1e-3 * r.radius)
}

fn overlap(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[1].min(b[1]) - a[0].max(b[0])
}

fn mark(b: &Bolt, k: usize, contacts: &mut [Contact]) {
    let fastener = |x: usize| x == b.body || b.nuts.contains(&x);
    let thread = (b.end == BoltEnd::ThreadedHole)
        .then(|| b.far.first().map(|f| f.part))
        .flatten();
    let held = |x: usize| b.clamped.contains(&x) || thread == Some(x);
    for c in contacts.iter_mut() {
        let [x, y] = c.bodies;
        if !(fastener(x) || held(x)) || !(fastener(y) || held(y)) {
            continue;
        }
        if fastener(x) || fastener(y) {
            // Around the axis: not a flat of the head on a wall.
            if off_axis(c.centre, b.origin, b.axis) <= 0.5 * b.diameter {
                c.bolt.get_or_insert(k);
            }
        } else if c
            .normal_of(x)
            .is_some_and(|n| n.cross(b.axis).length() <= SAME_DIRECTION)
        {
            c.held_by.push(k);
        }
    }
}

impl Search<'_> {
    /// The bolts of `body` on one of its axes (two for a pin with a collar
    /// in the middle and nuts on both ends).
    fn on_axis(&self, body: usize, origin: DVec3, dir: DVec3) -> Vec<Bolt> {
        let heads = self.heads(body, origin, dir);
        let mut out: Vec<Bolt> = heads
            .iter()
            .filter_map(|h| self.from_head(body, origin, dir, h, &heads))
            .collect();
        if out.is_empty() {
            out.extend(self.stud(body, origin, dir));
        }
        out
    }

    /// How far a body reaches from an axis.
    fn reach(&self, body: usize, origin: DVec3, dir: DVec3) -> f64 {
        self.bodies[body]
            .tris
            .iter()
            .flatten()
            .flatten()
            .map(|p| off_axis(*p, origin, dir))
            .fold(0.0, f64::max)
    }

    /// The faces of `body` around the axis that press on another body.
    fn heads(&self, body: usize, origin: DVec3, dir: DVec3) -> Vec<Head> {
        let b = &self.bodies[body];
        let mut out: Vec<Head> = Vec::new();
        for &k in &self.of[body] {
            let c = &self.contacts[k];
            let Some(f) = c.face_of(body) else { continue };
            let points = || b.tris[f].iter().flatten();
            let head = match (&c.kind, &b.solid.faces[f].surface) {
                (ContactKind::PlaneOnPlane { .. }, _) => {
                    let Some(n) = c.normal_of(body) else { continue };
                    if n.cross(dir).length() > SAME_DIRECTION {
                        continue;
                    }
                    let outer = points()
                        .map(|p| off_axis(*p, origin, dir))
                        .fold(0.0, f64::max);
                    let Some(middle) = middle(&b.tris[f]) else {
                        continue;
                    };
                    // A ring around the axis, not a plate with a boss on it.
                    if off_axis(middle, origin, dir) > 0.25 * outer {
                        continue;
                    }
                    Head {
                        at: (c.centre - origin).dot(dir),
                        side: n.dot(dir).signum(),
                        outer,
                        depth: 0.0,
                        contacts: vec![k],
                    }
                }
                (ContactKind::General { .. }, Surface::Cone(cone)) => {
                    let face = &b.solid.faces[f];
                    if face.reversed
                        || cone.frame.z.cross(dir).length() > SAME_DIRECTION
                        || off_axis(cone.frame.origin, origin, dir) > 1e-3 * (1.0 + cone.radius)
                    {
                        continue;
                    }
                    // Flush at its wide end, the shank at the narrow one.
                    let at = |p: &DVec3| (off_axis(*p, origin, dir), (*p - origin).dot(dir));
                    let wide = points().map(at).max_by(|x, y| x.0.total_cmp(&y.0));
                    let narrow = points().map(at).min_by(|x, y| x.0.total_cmp(&y.0));
                    let (Some(w), Some(n)) = (wide, narrow) else {
                        continue;
                    };
                    Head {
                        at: w.1,
                        side: (n.1 - w.1).signum(),
                        outer: w.0,
                        depth: (n.1 - w.1).abs(),
                        contacts: vec![k],
                    }
                }
                _ => continue,
            };
            let same = out
                .iter_mut()
                .find(|h| h.side == head.side && (h.at - head.at).abs() <= self.tol);
            match same {
                Some(h) => {
                    h.contacts.extend(head.contacts);
                    h.outer = h.outer.max(head.outer);
                }
                None => out.push(head),
            }
        }
        out
    }

    /// The pins that follow a head, along `d` from `o`.
    fn shank(&self, body: usize, o: DVec3, d: DVec3, head: &Head) -> Vec<&Round> {
        let mut pins: Vec<(&Round, [f64; 2])> = self.bodies[body]
            .rounds
            .iter()
            .filter(|r| r.pin && coaxial(r, o, d) && r.radius < 0.98 * head.outer)
            .map(|r| (r, r.span_along(o, d)))
            .filter(|(_, s)| s[1] > SHORT)
            .collect();
        pins.sort_by(|a, b| a.1[0].total_cmp(&b.1[0]));
        let mut end = head.depth;
        let mut out = Vec::new();
        for (r, s) in pins {
            // A fillet or an undercut may lie between them.
            if s[0] <= end + 0.6 * r.radius {
                end = end.max(s[1]);
                out.push(r);
            }
        }
        out
    }

    /// The holes around these pins of `body`, in order along `d` from `o`;
    /// only what is beyond `from` counts.
    fn members(&self, body: usize, pins: &[&Round], o: DVec3, d: DVec3, from: f64) -> Vec<Member> {
        let Some(first) = pins.first() else {
            return Vec::new();
        };
        let around = pins.iter().fold(None, |b, r| {
            let [s, e] = r.span_along(o, d);
            let wide = DVec3::splat(r.radius);
            let (p, q) = (o + d * s, o + d * e);
            crate::body::join(b, (p.min(q) - wide, p.max(q) + wide))
        });
        let around = around.unwrap_or((first.origin, first.origin));
        let mut out: Vec<Member> = Vec::new();
        for k in self.tree.overlapping(around.0, around.1) {
            let m = self.owner[k];
            if m == body || box_gap(&self.boxes[k], &around) > 0.0 {
                continue;
            }
            for h in self.bodies[m].rounds.iter().filter(|r| !r.pin) {
                let Some(off) = h.off(o, d) else { continue };
                let span = h.span_along(o, d);
                let best = pins
                    .iter()
                    .filter(|p| {
                        h.radius >= TIGHTEST * p.radius
                            && h.radius <= WIDEST * p.radius + WIDER
                            && off <= (h.radius - p.radius).max(0.0) + self.tol
                    })
                    .map(|p| (p.radius, overlap(p.span_along(o, d), span)))
                    .max_by(|x, y| x.1.total_cmp(&y.1));
                let Some((radius, common)) = best else {
                    continue;
                };
                if common > SHORT && span[1] > from + SHORT {
                    out.push(Member {
                        body: m,
                        faces: h.faces.clone(),
                        span,
                        tight: h.radius <= radius + self.tol,
                    });
                }
            }
        }
        out.sort_by(|a, b| {
            (a.span[0] + a.span[1])
                .total_cmp(&(b.span[0] + b.span[1]))
                .then(a.body.cmp(&b.body))
        });
        out
    }

    /// Where, along `d` from `o`, `body` presses on one of `parts` with a
    /// face looking along `way`, nearest to `near`; and all its contacts
    /// there.
    fn seat(
        &self,
        body: usize,
        parts: &[usize],
        (o, d): (DVec3, DVec3),
        way: DVec3,
        near: f64,
    ) -> Option<(f64, Vec<usize>)> {
        let found: Vec<(f64, usize)> = self.of[body]
            .iter()
            .filter_map(|&k| {
                let c = &self.contacts[k];
                let (other, _) = c.other(body)?;
                let faces_it = c.normal_of(body)?.dot(way) > 0.999;
                (faces_it && parts.contains(&other)).then(|| ((c.centre - o).dot(d), k))
            })
            .collect();
        let at = found
            .iter()
            .min_by(|x, y| (x.0 - near).abs().total_cmp(&(y.0 - near).abs()))?
            .0;
        let here = found
            .iter()
            .filter(|x| (x.0 - at).abs() <= self.tol)
            .map(|x| x.1)
            .collect();
        Some((at, here))
    }

    /// The bearings of `body` in these contacts, one for each part.
    fn bearings(&self, body: usize, contacts: &[usize]) -> Vec<Bearing> {
        let mut out: Vec<Bearing> = Vec::new();
        for &k in contacts {
            let c = &self.contacts[k];
            let (Some(f), Some((part, g))) = (c.face_of(body), c.other(body)) else {
                continue;
            };
            let at = out.iter().position(|b| b.part == part).unwrap_or_else(|| {
                out.push(Bearing {
                    fastener: body,
                    fastener_faces: Vec::new(),
                    part,
                    part_faces: Vec::new(),
                    area: 0.0,
                });
                out.len() - 1
            });
            let b = &mut out[at];
            if !b.fastener_faces.contains(&f) {
                b.fastener_faces.push(f);
            }
            if !b.part_faces.contains(&g) {
                b.part_faces.push(g);
            }
            b.area += c.area;
        }
        out
    }

    /// The first two that follow each other in `stack` without flat faces
    /// touching across the axis.
    fn open(&self, stack: &[usize], d: DVec3) -> Option<(usize, usize)> {
        stack
            .windows(2)
            .find(|w| {
                w[0] != w[1]
                    && !self.of[w[0]].iter().any(|&k| {
                        let c = &self.contacts[k];
                        c.other(w[0]).is_some_and(|o| o.0 == w[1])
                            && c.normal_of(w[0])
                                .is_some_and(|n| n.cross(d).length() <= SAME_DIRECTION)
                    })
            })
            .map(|w| (w[0], w[1]))
    }

    /// The diameter of the shank over the clamped length: of the pin that
    /// takes most of it.
    fn diameter(pins: &[&Round], o: DVec3, d: DVec3, length: f64) -> Option<f64> {
        pins.iter()
            .map(|p| (p.radius, overlap(p.span_along(o, d), [0.0, length])))
            .filter(|x| x.1 > 0.0)
            .max_by(|x, y| x.1.total_cmp(&y.1))
            .map(|x| 2.0 * x.0)
    }

    fn from_head(
        &self,
        body: usize,
        origin: DVec3,
        dir: DVec3,
        head: &Head,
        heads: &[Head],
    ) -> Option<Bolt> {
        let (o, d) = (origin + dir * head.at, dir * head.side);
        let pins = self.shank(body, o, d, head);
        let members = self.members(body, &pins, o, d, 0.0);
        let seats = self.bearings(body, &head.contacts);

        let second = heads
            .iter()
            .filter(|h| h.side != head.side)
            .map(|h| (h, (h.at - head.at) * head.side))
            .filter(|x| x.1 > SHORT)
            .min_by(|x, y| x.1.total_cmp(&y.1));
        if let Some((other, length)) = second {
            // Seen from both heads; one of them tells it.
            if head.side < 0.0 {
                return None;
            }
            let clamped = order(members.iter().filter(|m| m.span[0] < length - SHORT));
            if clamped.len() < 2 {
                return None;
            }
            return Some(Bolt {
                body,
                nuts: Vec::new(),
                end: BoltEnd::Head,
                origin: o,
                axis: d,
                diameter: Self::diameter(&pins, o, d, length)?,
                clamped_length: length,
                // Measured when all are found.
                bearing: [0.0; 2],
                open: self.open(&clamped, d),
                clamped,
                head: seats,
                far: self.bearings(body, &other.contacts),
                sure: true,
            });
        }

        let last = members.last().filter(|m| m.tight)?;
        let clamped = order(members.iter().filter(|m| m.body != last.body));
        if !seats.iter().any(|s| clamped.contains(&s.part)) {
            return None;
        }
        let radius = pins.iter().map(|p| p.radius).fold(0.0, f64::max);
        let near = last.span[0];
        let seat = self
            .seat(last.body, &clamped, (o, d), -d, near)
            // Beyond a chamfer or a counterbore, but not somewhere else.
            .filter(|s| (s.0 - near).abs() <= 2.0 * radius);
        let length = seat.as_ref().map_or(near, |s| s.0);
        if length <= SHORT {
            return None;
        }
        let nut = self.reach(last.body, o, d) <= SMALL * radius;
        let mut stack = clamped.clone();
        stack.push(last.body);
        let open = self.open(&stack, d);
        let loose = members.iter().any(|m| m.body != last.body && !m.tight);
        let far = if nut {
            seat.map_or(Vec::new(), |s| self.bearings(last.body, &s.1))
        } else {
            let engaged = pins
                .iter()
                .filter(|p| overlap(p.span_along(o, d), last.span) > SHORT)
                .flat_map(|p| p.faces.iter().copied())
                .collect();
            vec![Bearing {
                fastener: body,
                fastener_faces: engaged,
                part: last.body,
                part_faces: last.faces.clone(),
                area: 0.0,
            }]
        };
        Some(Bolt {
            body,
            nuts: if nut { vec![last.body] } else { Vec::new() },
            end: if nut {
                BoltEnd::Nut
            } else {
                BoltEnd::ThreadedHole
            },
            origin: o,
            axis: d,
            diameter: Self::diameter(&pins, o, d, length)?,
            clamped_length: length,
            clamped,
            head: seats,
            far,
            // Measured when all are found.
            bearing: [0.0; 2],
            open,
            sure: open.is_none() && (nut || loose),
        })
    }

    /// A pin without a head and with a nut at both ends.
    fn stud(&self, body: usize, origin: DVec3, dir: DVec3) -> Option<Bolt> {
        let pins: Vec<&Round> = self.bodies[body]
            .rounds
            .iter()
            .filter(|r| r.pin && coaxial(r, origin, dir))
            .collect();
        let members = self.members(body, &pins, origin, dir, f64::NEG_INFINITY);
        let (first, last) = (members.first()?, members.last()?);
        let radius = pins.iter().map(|p| p.radius).fold(0.0, f64::max);
        let is_nut = |m: &Member| m.tight && self.reach(m.body, origin, dir) <= SMALL * radius;
        if first.body == last.body || !is_nut(first) || !is_nut(last) {
            return None;
        }
        let clamped = order(
            members
                .iter()
                .filter(|m| m.body != first.body && m.body != last.body),
        );
        let frame = (origin, dir);
        let (start, at_start) = self.seat(first.body, &clamped, frame, dir, first.span[1])?;
        let (end, at_end) = self.seat(last.body, &clamped, frame, -dir, last.span[0])?;
        let length = end - start;
        if length <= SHORT {
            return None;
        }
        let o = origin + dir * start;
        let loose = members[1..members.len() - 1].iter().any(|m| !m.tight);
        let open = self.open(&clamped, dir);
        Some(Bolt {
            body,
            nuts: vec![first.body, last.body],
            end: BoltEnd::Nut,
            origin: o,
            axis: dir,
            diameter: Self::diameter(&pins, o, dir, length)?,
            clamped_length: length,
            clamped,
            head: self.bearings(first.body, &at_start),
            far: self.bearings(last.body, &at_end),
            // Measured when all are found.
            bearing: [0.0; 2],
            open,
            sure: open.is_none() && loose,
        })
    }
}

/// The bodies of these holes in order, each once.
fn order<'a>(members: impl Iterator<Item = &'a Member>) -> Vec<usize> {
    let mut out = Vec::new();
    for m in members {
        if !out.contains(&m.body) {
            out.push(m.body);
        }
    }
    out
}

/// Whether `body` is a washer (or a nut) of bolt `b`: small around it.
pub(crate) fn is_small(bodies: &[Body], b: &Bolt, body: usize) -> bool {
    bodies[body]
        .tris
        .iter()
        .flatten()
        .flatten()
        .all(|p| off_axis(*p, b.origin, b.axis) <= SMALL * b.diameter / 2.0)
}

/// The middle of a face by its triangles; `None` when they have no area.
fn middle(tris: &[Corners]) -> Option<DVec3> {
    let area: f64 = tris.iter().map(tri_area).sum();
    let sum: DVec3 = tris
        .iter()
        .map(|t| (t[0] + t[1] + t[2]) / 3.0 * tri_area(t))
        .sum();
    let middle = sum / area;
    middle.is_finite().then_some(middle)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A face without an area once passed for a ring around the axis.
    #[test]
    fn a_face_without_an_area_has_no_middle() {
        let line = [DVec3::ZERO, DVec3::X, DVec3::X * 2.0];
        assert_eq!(middle(&[line]), None);
        assert_eq!(middle(&[]), None);
        let flat = [DVec3::ZERO, DVec3::X * 3.0, DVec3::Y * 3.0];
        let found = middle(&[flat, line]).unwrap();
        assert!((found - DVec3::new(1.0, 1.0, 0.0)).length() < 1e-12);
    }
}
