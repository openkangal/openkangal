// SPDX-License-Identifier: AGPL-3.0-or-later
//! Metal pressed out of a sheet (docs/design/sheetmetal-stamps.md): a section
//! through the sheet carried along the rim of the stamp. Rims are lines and
//! arcs and so are sections, so every face is a plane, a cylinder, a cone or a
//! torus and nothing is fitted.
//!
//! A section lies in the plane `(d, z)`: `d` from the rim inwards, `z` the way
//! the stamp is pressed, 0 on the face the punch meets and `T` on the other
//! one. Its first point is `(0, 0)` and its last `(0, T)`; between these two is
//! the rim, where the piece stands in the sheet.

use super::SheetError;
use crate::brep::{CoEdge, EdgeId, Solid, VertexId};
use crate::curve::{Circle, Curve, Line};
use crate::geom::{Frame, Plane};
use crate::profile::{arc_mid, circle_points, Loop, LoopKind, Region, Seg};
use crate::surface::{Cone, Cylinder, Surface, Torus};
use crate::tol::LINEAR;
use glam::{DVec2, DVec3};
use std::f64::consts::{FRAC_PI_2, TAU};

/// Directions that differ by less run on into each other.
const SMOOTH: f64 = 1e-6;

const fn refused(why: &'static str) -> SheetError {
    SheetError::Refused(why)
}

const SHARP: SheetError =
    refused("the outline of the stamp has a sharp corner; round it, or give a corner radius");
const TIGHT: SheetError =
    refused("a round of the stamp's outline is too tight for its height and radii");
const NARROW: SheetError = refused("the stamp is too narrow for its height and radii");

/// A line of lines and arcs in the plane of a wall with the stamp on its left:
/// round it when it is closed, or along the sides that hang on the sheet.
#[derive(Clone, Debug, PartialEq)]
pub struct Rim {
    /// One more than `segs` when it is open.
    pub points: Vec<DVec2>,
    pub segs: Vec<Seg>,
    pub closed: bool,
}

/// A circle in three arcs, so that no two of its pieces have the same ends.
pub(super) fn circle_rim(center: DVec2, radius: f64) -> Rim {
    let point = |k: usize| center + DVec2::from_angle(TAU * k as f64 / 3.0) * radius;
    let arc = Seg::Arc {
        center,
        radius,
        ccw: true,
    };
    Rim {
        points: (0..3).map(point).collect(),
        segs: vec![arc; 3],
        closed: true,
    }
}

impl Rim {
    /// The closed outline `l`, the stamp inside it.
    pub(super) fn of_loop(l: &Loop) -> Result<Rim, SheetError> {
        if let LoopKind::Circle { center, radius } = l.kind {
            return Ok(circle_rim(center, radius));
        }
        if l.segs.iter().any(|s| matches!(s, Seg::Spline { .. })) {
            return Err(refused("the outline of a stamp holds lines and arcs only"));
        }
        let l = match l.exact_area() < 0.0 {
            true => l.reversed(),
            false => l.clone(),
        };
        // Two edges alone would share both their ends.
        let mut rim = Rim {
            points: l.points,
            segs: l.segs,
            closed: true,
        };
        while rim.segs.len() < 3 {
            let at = (0..rim.segs.len()).find(|j| matches!(rim.segs[*j], Seg::Arc { .. }));
            let Some(j) = at else {
                return Err(refused("the outline of the stamp holds no area"));
            };
            let [a, b] = rim.ends(j);
            let Seg::Arc { center, ccw, .. } = rim.segs[j] else {
                return Err(SHARP);
            };
            let middle = match ccw {
                true => arc_mid(center, a, b),
                false => arc_mid(center, b, a),
            };
            rim.points.insert(j + 1, middle);
            rim.segs.insert(j + 1, rim.segs[j].clone());
        }
        Ok(rim)
    }

    /// The ends of piece `j`.
    pub(super) fn ends(&self, j: usize) -> [DVec2; 2] {
        [self.points[j], self.points[(j + 1) % self.points.len()]]
    }

    /// The direction to the left of piece `j` at its point `p`.
    fn left(&self, j: usize, p: DVec2) -> DVec2 {
        let [a, b] = self.ends(j);
        match &self.segs[j] {
            Seg::Arc { center, ccw, .. } => {
                (*center - p).normalize_or_zero() * if *ccw { 1.0 } else { -1.0 }
            }
            _ => (b - a).normalize_or_zero().perp(),
        }
    }

    /// The direction inwards at every point; refused at a sharp corner.
    fn inwards(&self) -> Result<Vec<DVec2>, SheetError> {
        let n = self.segs.len();
        let at = |i: usize| {
            let p = self.points[i];
            let before = match (self.closed, i) {
                (true, i) => Some((i + n - 1) % n),
                (false, i) => i.checked_sub(1),
            };
            let after = (i < n).then_some(i);
            let own = after.or(before).map(|j| self.left(j, p)).ok_or(SHARP)?;
            let other = before.map_or(own, |j| self.left(j, p));
            match own.distance(other) < SMOOTH && own != DVec2::ZERO {
                true => Ok(own),
                false => Err(SHARP),
            }
        };
        (0..self.points.len()).map(at).collect()
    }

    /// The direction to the left at every point of an open line.
    pub(super) fn directions(&self) -> Result<Vec<DVec2>, SheetError> {
        self.inwards().map_err(|_| {
            refused("the line of a bead has to run on smoothly; round its corners in the sketch")
        })
    }

    /// The line `d` inwards of the rim as points.
    fn inside(&self, d: f64) -> Result<Vec<DVec2>, SheetError> {
        let left = self.inwards()?;
        let mut out = Vec::new();
        for j in 0..self.segs.len() {
            let [a, b] = self.ends(j);
            let own = [a, b].map(|p| p + self.left(j, p) * d);
            out.push(own[0]);
            if let Seg::Arc {
                center,
                radius,
                ccw,
            } = &self.segs[j]
            {
                let moved = Seg::Arc {
                    center: *center,
                    radius: if *ccw { radius - d } else { radius + d },
                    ccw: *ccw,
                };
                out.extend(moved.samples(own[0], own[1]));
            }
        }
        if !self.closed {
            let last = self.points.len() - 1;
            out.push(self.points[last] + left[last] * d);
        }
        out.dedup_by(|p, q| p.distance(*q) <= LINEAR);
        if out.len() > 1 && out[0].distance(out[out.len() - 1]) <= LINEAR {
            out.pop();
        }
        Ok(out)
    }

    /// Itself moved by `f`, which keeps lengths; `mirrored`: and turns the
    /// plane over.
    pub(super) fn map(&self, f: &dyn Fn(DVec2) -> DVec2, mirrored: bool) -> Rim {
        let mut points: Vec<DVec2> = self.points.iter().map(|p| f(*p)).collect();
        // Turned over and run through the other way round, an arc turns as
        // before.
        let mut segs: Vec<Seg> = self
            .segs
            .iter()
            .map(|s| match s {
                Seg::Arc {
                    center,
                    radius,
                    ccw,
                } => Seg::Arc {
                    center: f(*center),
                    radius: *radius,
                    ccw: *ccw,
                },
                other => other.clone(),
            })
            .collect();
        if mirrored {
            points.reverse();
            segs.reverse();
            if self.closed {
                // The piece between the last point and the first one was the
                // last, so it is the first now: begin with the point before it.
                points.rotate_right(1);
            }
        }
        Rim {
            points,
            segs,
            closed: self.closed,
        }
    }
}

/// A section through the pressed metal.
#[derive(Clone, Debug)]
pub(super) struct Section {
    points: Vec<DVec2>,
    /// The piece from point `k` to the next one round.
    segs: Vec<Seg>,
    /// The piece that is no face: there the stamp has a floor, from this
    /// point on up to the next one.
    floor: Option<usize>,
}

/// Puts a section together, pieces without length left out.
struct Draw(Section);

impl Draw {
    fn new() -> Draw {
        Draw(Section {
            points: vec![DVec2::ZERO],
            segs: Vec::new(),
            floor: None,
        })
    }

    fn at(&self) -> DVec2 {
        self.0.points[self.0.points.len() - 1]
    }

    fn line(&mut self, to: DVec2) {
        if self.at().distance(to) > LINEAR {
            self.0.points.push(to);
            self.0.segs.push(Seg::Line);
        }
    }

    fn arc(&mut self, center: DVec2, ccw: bool, to: DVec2) {
        let radius = to.distance(center);
        self.0.points.push(to);
        self.0.segs.push(Seg::Arc {
            center,
            radius,
            ccw,
        });
    }

    /// The last point is `(0, T)`; the rim closes the section.
    fn done(mut self) -> Section {
        self.0.segs.push(Seg::Line);
        self.0
    }
}

/// How deep a stamp is pressed and the shape of its side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Side {
    /// From a face of the sheet to the same face of the floor.
    pub depth: f64,
    /// Between the sheet and the straight part of the side, radians, at most a
    /// right angle.
    pub angle: f64,
    /// The inner radii at the foot and at the top.
    pub foot: f64,
    pub top: f64,
}

/// The lengths of a side in a sheet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SideRun {
    /// The straight part.
    pub straight: f64,
    /// From the rim to the floor, along the sheet.
    pub run: f64,
    /// Along the middle of the metal.
    pub middle: f64,
}

impl Side {
    pub(super) fn validate(&self) -> Result<(), SheetError> {
        let good = |v: f64| v.is_finite() && v > LINEAR;
        if !good(self.depth) {
            return Err(SheetError::BadValue(
                "the height of the stamp must be greater than 0",
            ));
        }
        if !(good(self.foot) && good(self.top)) {
            return Err(SheetError::BadValue(
                "the radii of the stamp must be greater than 0",
            ));
        }
        let angle = self.angle.is_finite() && self.angle > 0.0;
        if !angle || self.angle > FRAC_PI_2 + 1e-9 {
            return Err(SheetError::BadValue(
                "the side of a stamp stands at more than 0 and at most 90 degrees",
            ));
        }
        Ok(())
    }

    /// The largest angle at which the height leaves room for both rounds;
    /// a right angle when any does.
    pub fn steepest(&self, thickness: f64) -> f64 {
        let s = self.foot + self.top + thickness;
        (1.0 - self.depth / s).max(0.0).acos()
    }

    pub fn run(&self, thickness: f64) -> Result<SideRun, SheetError> {
        self.validate()?;
        let s = self.foot + self.top + thickness;
        let (sin, cos) = self.angle.sin_cos();
        let straight = (self.depth - s * (1.0 - cos)) / sin;
        if straight < -LINEAR {
            return Err(refused(
                "the stamp is too low for this angle and these radii; make the angle or the radii smaller",
            ));
        }
        let straight = straight.max(0.0);
        Ok(SideRun {
            straight,
            run: s * sin + straight * cos,
            middle: s * self.angle + straight,
        })
    }

    /// The corners of both skins: the lower one from the rim in, the upper one
    /// from the floor out, with the centres of the foot and the top.
    fn corners(&self, t: f64, run: f64) -> ([DVec2; 3], [DVec2; 4], [DVec2; 2]) {
        let (sin, cos) = self.angle.sin_cos();
        let foot = DVec2::new(0.0, t + self.foot);
        let top = DVec2::new(run, self.depth - self.top);
        let from_foot = DVec2::new(sin, -cos);
        let from_top = -from_foot;
        let lower = [
            foot + from_foot * (self.foot + t),
            top + from_top * self.top,
            DVec2::new(run, self.depth),
        ];
        let upper = [
            DVec2::new(run, self.depth + t),
            top + from_top * (self.top + t),
            foot + from_foot * self.foot,
            DVec2::new(0.0, t),
        ];
        (lower, upper, [foot, top])
    }

    /// One side with a floor behind it.
    pub(super) fn section(&self, t: f64) -> Result<Section, SheetError> {
        let run = self.run(t)?.run;
        let (lower, upper, [foot, top]) = self.corners(t, run);
        let mut d = Draw::new();
        d.arc(foot, true, lower[0]);
        d.line(lower[1]);
        d.arc(top, false, lower[2]);
        d.0.floor = Some(d.0.points.len() - 1);
        d.0.points.push(upper[0]);
        d.0.segs.push(Seg::Line);
        d.arc(top, true, upper[1]);
        d.line(upper[2]);
        d.arc(foot, false, upper[3]);
        Ok(d.done())
    }

    /// Two sides opposite each other, `span` apart, with a strip between them.
    pub(super) fn bridge(&self, t: f64, span: f64) -> Result<Section, SheetError> {
        let run = self.run(t)?.run;
        if span < 2.0 * run - LINEAR {
            return Err(NARROW);
        }
        let (lower, upper, [foot, top]) = self.corners(t, run);
        let over = |p: DVec2| DVec2::new(span - p.x, p.y);
        let mut d = Draw::new();
        d.arc(foot, true, lower[0]);
        d.line(lower[1]);
        d.arc(top, false, lower[2]);
        d.line(over(lower[2]));
        d.arc(over(top), false, over(lower[1]));
        d.line(over(lower[0]));
        d.arc(over(foot), true, over(DVec2::ZERO));
        d.line(over(upper[3]));
        d.arc(over(foot), false, over(upper[2]));
        d.line(over(upper[1]));
        d.arc(over(top), true, over(upper[0]));
        d.line(upper[0]);
        d.arc(top, true, upper[1]);
        d.line(upper[2]);
        d.arc(foot, false, upper[3]);
        Ok(d.done())
    }
}

/// A wall bent out of the sheet by `turn`, inner radius `r`, then `straight`.
pub(super) fn bent(t: f64, r: f64, turn: f64, straight: f64) -> Section {
    let (sin, cos) = turn.sin_cos();
    let (axis, out, along) = (
        DVec2::new(0.0, t + r),
        DVec2::new(sin, -cos),
        DVec2::new(cos, sin) * straight,
    );
    let [low, high] = [r + t, r].map(|r| axis + out * r);
    let mut d = Draw::new();
    d.arc(axis, true, low);
    d.line(low + along);
    d.line(high + along);
    d.line(high);
    d.arc(axis, false, DVec2::new(0.0, t));
    d.done()
}

/// Turns a piece of a line round.
fn back(c: CoEdge) -> CoEdge {
    CoEdge {
        reversed: !c.reversed,
        ..c
    }
}

fn back_all(all: &[CoEdge]) -> Vec<CoEdge> {
    all.iter().rev().map(|c| back(*c)).collect()
}

struct Press<'a> {
    plane: Plane,
    up: DVec3,
    rim: &'a Rim,
    section: &'a Section,
    out: Solid,
}

/// The metal of the section `section` along `rim`. `plane` is the face the
/// punch meets, its normal the way the metal goes.
pub(super) fn pressed(plane: &Plane, rim: &Rim, section: &Section) -> Result<Solid, SheetError> {
    let inwards = rim.inwards()?;
    let depths = section.points.iter().map(|p| p.x);
    let deepest = depths.fold(0.0, f64::max);
    for seg in &rim.segs {
        let Seg::Arc { radius, ccw, .. } = seg else {
            continue;
        };
        let at = |d: f64| if *ccw { radius - d } else { radius + d };
        let tube = |s: &Seg| match s {
            Seg::Arc { center, radius, .. } => at(center.x) - radius > LINEAR,
            _ => true,
        };
        if at(deepest) <= LINEAR || !section.segs.iter().all(tube) {
            return Err(TIGHT);
        }
    }
    if section.floor.is_some() {
        let ring = rim.inside(deepest)?;
        let area = Loop::polygon(ring.clone(), (0..ring.len()).collect()).exact_area();
        if ring.len() < 3 || area <= LINEAR || !super::flat::is_simple(&ring) {
            return Err(NARROW);
        }
    }
    let mut press = Press {
        plane: *plane,
        up: plane.normal(),
        rim,
        section,
        out: Solid::default(),
    };
    press.make(&inwards);
    Ok(press.out)
}

impl Press<'_> {
    fn space(&self, v: DVec2) -> DVec3 {
        self.plane.x * v.x + self.plane.y * v.y
    }

    fn line(&mut self, a: VertexId, b: VertexId) -> CoEdge {
        let (p, q) = (self.out.vertices[a], self.out.vertices[b]);
        let line = Curve::Line(Line::through(p, q));
        CoEdge::fwd(self.out.add_edge(line, [0.0, p.distance(q)], a, b, false))
    }

    /// The piece of a circle from `a` to `b`, `ccw` about `x` cross `y`.
    fn arc(&mut self, circle: Circle, ccw: bool, a: VertexId, b: VertexId) -> CoEdge {
        let (from, to) = if ccw { (a, b) } else { (b, a) };
        let t = |p: DVec3| {
            let d = p - circle.center;
            d.dot(circle.y).atan2(d.dot(circle.x)).rem_euclid(TAU)
        };
        let range = [t(self.out.vertices[from]), t(self.out.vertices[to])];
        let edge: EdgeId = self
            .out
            .add_edge(Curve::Circle(circle), range, from, to, false);
        CoEdge {
            edge,
            reversed: !ccw,
        }
    }

    /// The direction opposite the middle of an arc from `a` to `b`: with it as
    /// the first axis no angle runs over the full turn.
    fn away(center: DVec2, ccw: bool, a: DVec2, b: DVec2) -> DVec2 {
        let (from, to) = if ccw { (a, b) } else { (b, a) };
        (center - arc_mid(center, from, to)).normalize_or(DVec2::X)
    }

    fn make(&mut self, inwards: &[DVec2]) {
        let (rim, section) = (self.rim, self.section);
        let (points, m) = (&section.points, section.points.len());
        let next = |k: usize| (k + 1) % m;
        let mut v: Vec<Vec<VertexId>> = Vec::new();
        for (p, n) in rim.points.iter().zip(inwards) {
            let row = points.iter().map(|s| {
                let at = self.plane.point(*p + *n * s.x, s.y);
                self.out.add_vertex(at)
            });
            v.push(row.collect());
        }
        // The section at every point of the rim.
        let mut across: Vec<Vec<Option<CoEdge>>> = Vec::new();
        for (i, n) in inwards.iter().enumerate() {
            let n3 = self.space(*n);
            let mut row = Vec::with_capacity(m);
            for (k, seg) in section.segs.iter().enumerate() {
                let (a, b) = (v[i][k], v[i][next(k)]);
                row.push(match seg {
                    _ if section.floor == Some(k) => None,
                    Seg::Arc {
                        center,
                        radius,
                        ccw,
                    } => {
                        let x = Self::away(*center, *ccw, points[k], points[next(k)]);
                        let y = x.perp();
                        let circle = Circle {
                            center: self.plane.point(rim.points[i] + *n * center.x, center.y),
                            x: n3 * x.x + self.up * x.y,
                            y: n3 * y.x + self.up * y.y,
                            radius: *radius,
                        };
                        Some(self.arc(circle, *ccw, a, b))
                    }
                    _ => Some(self.line(a, b)),
                });
            }
            across.push(row);
        }
        // The pieces of the rim at every point of the section.
        let mut along: Vec<Vec<CoEdge>> = Vec::new();
        for (j, seg) in rim.segs.iter().enumerate() {
            let i = (j + 1) % rim.points.len();
            let [p, q] = rim.ends(j);
            let mut row = Vec::with_capacity(m);
            for (k, s) in points.iter().enumerate() {
                let (a, b) = (v[j][k], v[i][k]);
                row.push(match seg {
                    Seg::Arc {
                        center,
                        radius,
                        ccw,
                    } => {
                        let x = Self::away(*center, *ccw, p, q);
                        let circle = Circle {
                            center: self.plane.point(*center, s.y),
                            x: self.space(x),
                            y: self.space(x.perp()),
                            radius: if *ccw { radius - s.x } else { radius + s.x },
                        };
                        self.arc(circle, *ccw, a, b)
                    }
                    _ => self.line(a, b),
                });
            }
            along.push(row);
        }
        for j in 0..rim.segs.len() {
            let i = (j + 1) % rim.points.len();
            for k in 0..m {
                let (Some(here), Some(there)) = (across[j][k], across[i][k]) else {
                    continue;
                };
                let (surface, reversed) = self.face(j, k, inwards[j]);
                let ring = vec![here, along[j][next(k)], back(there), back(along[j][k])];
                self.out.add_face(surface, reversed, vec![ring]);
            }
        }
        let last = rim.points.len() - 1;
        let mut lids: Option<[CoEdge; 2]> = None;
        if let Some(g) = section.floor {
            for (upper, k) in [(false, g), (true, g + 1)] {
                let mut ring: Vec<CoEdge> = along.iter().map(|row| row[k]).collect();
                if !rim.closed {
                    let close = self.line(v[last][k], v[0][k]);
                    ring.push(close);
                    lids = Some(match lids {
                        None => [close; 2],
                        Some([low, _]) => [low, close],
                    });
                }
                let plane = Plane {
                    origin: self.out.vertices[v[0][k]],
                    ..self.plane
                };
                let ring = if upper { ring } else { back_all(&ring) };
                let surface = Surface::Plane(plane);
                self.out.add_face(surface, !upper, vec![ring]);
            }
        }
        if !rim.closed {
            self.close(&across, lids, inwards, &v);
        }
        let all = (0..self.out.faces.len()).collect();
        self.out.add_lump(all);
    }

    /// The flat faces where an open rim ends.
    fn close(
        &mut self,
        across: &[Vec<Option<CoEdge>>],
        lids: Option<[CoEdge; 2]>,
        inwards: &[DVec2],
        v: &[Vec<VertexId>],
    ) {
        let last = across.len() - 1;
        let m = across[0].len();
        let some = |i: usize, range: std::ops::Range<usize>| -> Vec<CoEdge> {
            across[i][range].iter().filter_map(|c| *c).collect()
        };
        let at_end = Plane {
            origin: self.out.vertices[v[last][0]],
            x: self.space(inwards[last]),
            y: self.up,
        };
        match (self.section.floor, lids) {
            (Some(g), Some([low, high])) => {
                // One face from side to side, below the floor and above it.
                let mut ring = some(last, 0..g);
                ring.push(low);
                ring.extend(back_all(&some(0, 0..g)));
                ring.extend(back_all(&some(0, g + 1..m)));
                ring.push(back(high));
                ring.extend(some(last, g + 1..m));
                self.out.add_face(Surface::Plane(at_end), false, vec![ring]);
            }
            _ => {
                self.out
                    .add_face(Surface::Plane(at_end), false, vec![some(last, 0..m)]);
                let at_start = Plane {
                    origin: self.out.vertices[v[0][0]],
                    x: self.up,
                    y: self.space(inwards[0]),
                };
                let ring = back_all(&some(0, 0..m));
                self.out
                    .add_face(Surface::Plane(at_start), false, vec![ring]);
            }
        }
    }

    /// The surface of piece `k` of the section along piece `j` of the rim, and
    /// whether its normal looks into the metal.
    fn face(&self, j: usize, k: usize, inward: DVec2) -> (Surface, bool) {
        let points = &self.section.points;
        let (a, b) = (points[k], points[(k + 1) % points.len()]);
        let [p, q] = self.rim.ends(j);
        // Out of the metal: to the right of the section.
        let out = DVec2::new(b.y - a.y, a.x - b.x);
        let seg = &self.section.segs[k];
        match (&self.rim.segs[j], seg) {
            (
                Seg::Arc {
                    center,
                    radius,
                    ccw,
                },
                seg,
            ) => {
                let x = self.space(Self::away(*center, *ccw, p, q));
                let frame = |z: f64| Frame {
                    origin: self.plane.point(*center, z),
                    x,
                    y: self.up.cross(x),
                    z: self.up,
                };
                let at = |d: f64| if *ccw { radius - d } else { radius + d };
                // Away from the axis of the round is outwards of a rim that
                // turns to the left.
                let away = if *ccw { -out.x } else { out.x };
                match seg {
                    Seg::Arc {
                        center: c,
                        radius: tube,
                        ccw: around,
                    } => {
                        let torus = Torus {
                            frame: frame(c.y),
                            major: at(c.x),
                            minor: *tube,
                        };
                        (Surface::Torus(torus), !around)
                    }
                    _ if (b.y - a.y).abs() <= LINEAR => {
                        let plane = Plane {
                            origin: self.plane.point(*center, a.y),
                            ..self.plane
                        };
                        (Surface::Plane(plane), out.y < 0.0)
                    }
                    _ if (b.x - a.x).abs() <= LINEAR => {
                        let cylinder = Cylinder {
                            frame: frame(0.0),
                            radius: at(a.x),
                        };
                        (Surface::Cylinder(cylinder), away < 0.0)
                    }
                    _ => {
                        let cone = Cone {
                            frame: frame(a.y),
                            radius: at(a.x),
                            half_angle: ((at(b.x) - at(a.x)) / (b.y - a.y)).atan(),
                        };
                        (Surface::Cone(cone), away < 0.0)
                    }
                }
            }
            (_, seg) => {
                let n = self.space(inward);
                let t = self.space((q - p).normalize_or_zero());
                match seg {
                    Seg::Arc {
                        center,
                        radius,
                        ccw,
                    } => {
                        let x = Self::away(*center, *ccw, a, b);
                        let y = x.perp();
                        let cylinder = Cylinder {
                            frame: Frame {
                                origin: self.plane.point(p + inward * center.x, center.y),
                                x: n * x.x + self.up * x.y,
                                y: n * y.x + self.up * y.y,
                                z: t,
                            },
                            radius: *radius,
                        };
                        (Surface::Cylinder(cylinder), !ccw)
                    }
                    _ => {
                        let way = (b - a).normalize_or_zero();
                        let plane = Plane {
                            origin: self.plane.point(p + inward * a.x, a.y),
                            x: n * way.x + self.up * way.y,
                            y: t,
                        };
                        (Surface::Plane(plane), false)
                    }
                }
            }
        }
    }
}

/// The area inside a closed rim and the pieces `rest` that close an open one.
pub(super) fn opening(rim: &Rim, rest: &[DVec2]) -> Loop {
    let mut points = rim.points.clone();
    let mut segs = rim.segs.clone();
    if !rim.closed {
        points.extend(rest);
        segs.resize(points.len(), Seg::Line);
    }
    Loop {
        src: (0..points.len()).collect(),
        points,
        kind: LoopKind::Chain,
        segs,
    }
}

/// A round area.
pub(super) fn disc(center: DVec2, radius: f64) -> Region {
    Region {
        outer: Loop {
            points: circle_points(center, radius),
            kind: LoopKind::Circle { center, radius },
            src: vec![0],
            segs: Vec::new(),
        },
        holes: Vec::new(),
    }
}
