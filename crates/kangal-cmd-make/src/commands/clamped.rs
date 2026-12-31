// SPDX-License-Identifier: AGPL-3.0-or-later
//! A part as it lies on the machine: one face up, the zero of the program
//! somewhere on it (docs/design/tool-paths.md, "On the machine"). All places
//! are told from that zero, Z out of the face.

use super::hole_stages::{Head, Thread};
use crate::build::{support_plane, Shape};
use crate::command::Cx;
use crate::doc::{FeatureKind, HoleType};
use crate::drawing_generate::holes_of;
use crate::drawing_hole::HoleHead;
use crate::flat_outline::{borders, Border};
use crate::naming::FaceName;
use crate::sketch::{SketchEntity, Support};
use glam::{DVec2, DVec3, Vec3Swizzles};
use kangal_kernel::geom::Plane;
use kangal_kernel::spline::sample_params;
use kangal_kernel::tess_within::tessellate_within;
use kangal_paths::clear::Part;
use kangal_paths::piece::{turned, Piece, Ring};

/// Where the zero is, seen from above; it is on the top of the part.
pub const ZEROS: &[&str] = &["tpa_corner", "tpa_middle", "tpa_axes"];
/// How near the triangles are to the part, mm, and the most of them.
const SAG: f64 = 0.01;
const TRIANGLES: usize = 60_000;
/// Segments a turn of a curve that is no line and no arc.
const FINE: usize = 256;
/// Higher than this above its floor a border is a wall, mm.
const RISES: f64 = 1e-4;

/// A border as rings know it.
pub struct Edge {
    /// Against the clock.
    pub ring: Ring,
    pub outer: bool,
    /// How much of it has a wall, 0 to 1.
    pub walled: f64,
}

/// A hole that begins at `top` and goes straight down.
#[derive(Clone, Copy)]
pub struct Bore {
    pub top: DVec3,
    pub diameter: f64,
    pub depth: f64,
    pub through: bool,
    /// What is made on it after the drill.
    pub head: Option<Head>,
    pub thread: Option<Thread>,
}

pub struct Clamped {
    /// What it was made from.
    pub shape: Shape,
    pub part: Part,
    /// How far its triangles may be off, mm.
    pub sag: f64,
    /// The box around it; `hi.z` is 0.
    pub lo: DVec3,
    pub hi: DVec3,
    /// The height of the face.
    pub face: f64,
    pub edges: Vec<Edge>,
    frame: Frame,
    pub bores: Vec<Bore>,
    /// Holes that go another way than straight down.
    pub aslant: usize,
    /// Those that get narrower all the way down: no drill makes them.
    pub conical: usize,
}

#[derive(Clone, Copy)]
struct Frame {
    plane: Plane,
    normal: DVec3,
    zero: DVec3,
}

impl Frame {
    fn turned(&self, d: DVec3) -> DVec3 {
        DVec3::new(d.dot(self.plane.x), d.dot(self.plane.y), d.dot(self.normal))
    }

    fn place(&self, p: DVec3) -> DVec3 {
        self.turned(p - self.plane.origin) - self.zero
    }
}

/// `curve` moved by `-zero`, as lines and arcs.
fn pieces(curve: &SketchEntity, zero: DVec2) -> Option<Vec<Piece>> {
    let line = |a: DVec2, b: DVec2| Piece::Line {
        a: a - zero,
        b: b - zero,
    };
    let arc = |a: DVec2, b: DVec2, centre: DVec2| Piece::Arc {
        a: a - zero,
        b: b - zero,
        centre: centre - zero,
        ccw: true,
    };
    Some(match curve {
        SketchEntity::Line { a, b } => vec![line(*a, *b)],
        SketchEntity::Circle { center, radius } => {
            let a = *center + DVec2::X * *radius;
            vec![arc(a, a, *center)]
        }
        SketchEntity::Arc { center, start, end } => vec![arc(*start, *end, *center)],
        SketchEntity::Point { .. } => return None,
        other => {
            let c = other.exact_curve()?;
            let [a, b] = c.domain();
            let at = sample_params(&c, a, b, FINE);
            let p: Vec<DVec2> = at.into_iter().map(|t| c.eval(t)).collect();
            p.windows(2).map(|p| line(p[0], p[1])).collect()
        }
    })
}

/// The curves of a border one after the other, whichever way each was drawn.
fn ring(border: &Border, zero: DVec2) -> Option<Ring> {
    let mut left = Vec::new();
    for c in &border.curves {
        left.push(pieces(c, zero)?);
    }
    let mut out: Ring = Vec::new();
    while !left.is_empty() {
        let Some(end) = out.last().map(Piece::end) else {
            out = left.remove(0);
            continue;
        };
        let far = |p: &Vec<Piece>| {
            let ends = [p.first().map(Piece::start), p.last().map(Piece::end)];
            ends.map(|q| q.map_or(f64::MAX, |q| q.distance(end)))
        };
        let least = |p: &Vec<Piece>| far(p)[0].min(far(p)[1]);
        let next = (0..left.len()).min_by(|a, b| least(&left[*a]).total_cmp(&least(&left[*b])))?;
        let own = left.remove(next);
        let [ahead, back] = far(&own);
        if ahead.min(back) > 1e-5 {
            return None;
        }
        match ahead <= back {
            true => out.extend(own),
            false => out.extend(own.iter().rev().map(Piece::reversed)),
        }
    }
    Some(turned(&out, true))
}

fn edge(border: &Border, zero: DVec2) -> Option<Edge> {
    let long = |c: &SketchEntity| {
        let own = pieces(c, zero).unwrap_or_default();
        own.iter().map(Piece::length).sum::<f64>()
    };
    let (mut whole, mut walled) = (0.0, 0.0);
    for (c, high) in border.curves.iter().zip(&border.high) {
        let own = long(c);
        whole += own;
        walled += if *high > RISES { own } else { 0.0 };
    }
    Some(Edge {
        ring: ring(border, zero)?,
        outer: border.outer,
        walled: walled / whole.max(1e-12),
    })
}

impl Clamped {
    /// The body of `face` with that face up, `zero` a place in [`ZEROS`].
    pub fn new(cx: &Cx, face: &FaceName, zero: usize) -> Result<Clamped, &'static str> {
        let plane = support_plane(&cx.doc, &cx.build, &Support::Face(*face))
            .map_err(|_| "err_outline_not_flat")?;
        let shape = cx.build.shape(face.feature).ok_or("err_outline_none")?;
        let normal = plane.normal().normalize_or_zero();
        let axes = [plane.x, plane.y, normal];
        let (spans, _) =
            kangal_kernel::extents::along(&shape.solid, &axes).ok_or("err_tpa_shape")?;
        let from = [0, 1, 2].map(|k| plane.origin.dot(axes[k]));
        let lo = DVec3::from([0, 1, 2].map(|k| spans[k][0] - from[k]));
        let hi = DVec3::from([0, 1, 2].map(|k| spans[k][1] - from[k]));
        let zero = match zero {
            0 => lo.xy(),
            1 => (lo.xy() + hi.xy()) / 2.0,
            _ => DVec2::ZERO,
        }
        .extend(hi.z);
        let frame = Frame {
            plane,
            normal,
            zero,
        };
        let near = tessellate_within(&shape.solid, SAG, TRIANGLES);
        let part = Part::new(near.mesh.tris.iter().map(|t| t.p.map(|p| frame.place(p))));
        let found = borders(&cx.doc, &cx.build, face)?;
        let edges: Option<Vec<Edge>> = found.iter().map(|b| edge(b, zero.xy())).collect();
        let mut out = Clamped {
            shape: shape.clone(),
            part,
            sag: near.sag,
            lo: lo - zero,
            hi: hi - zero,
            face: -zero.z,
            edges: edges.ok_or("err_outline_curve")?,
            frame,
            bores: Vec::new(),
            aslant: 0,
            conical: 0,
        };
        let frame = out.frame;
        out.drilled(cx, &frame);
        Ok(out)
    }

    fn drilled(&mut self, cx: &Cx, frame: &Frame) {
        for hole in holes_of(&cx.doc, &cx.build) {
            let named = |f: &&crate::doc::Feature| f.name == hole.spec.feature;
            let own = cx.doc.state.features.iter().find(named);
            let made = match own.map(|f| &f.kind) {
                Some(FeatureKind::Hole(h)) => Some(h),
                _ => None,
            };
            let own = own.map(|f| f.id);
            // Of this body, not of another one.
            if !self.shape.faces.iter().any(|f| Some(f.feature) == own) {
                continue;
            }
            if made.is_some_and(|h| h.kind == HoleType::Tapered) {
                self.conical += hole.places.len();
                continue;
            }
            let head = hole.spec.head.map(|h| match h {
                HoleHead::Bore { diameter, depth } => Head::Bore { diameter, depth },
                HoleHead::Sink { diameter, angle } => Head::Sink {
                    diameter,
                    angle: angle.to_radians(),
                },
                HoleHead::Drill {
                    diameter,
                    depth,
                    angle,
                } => Head::Drill {
                    diameter,
                    depth,
                    angle: angle.to_radians(),
                },
            });
            // The size of a thread told on the face afterwards is not known
            // here: its pitch stays 0 and no tap is taken.
            let thread = hole.spec.thread.as_ref().map(|t| {
                let own = made.map(|h| h.thread).filter(|t| t.threaded);
                Thread {
                    diameter: own.map_or(0.0, |t| t.diameter),
                    pitch: own.map_or(0.0, |t| t.pitch),
                    depth: t.depth,
                    left: t.left,
                }
            });
            for [top, dir] in &hole.places {
                if frame.turned(*dir).z > -1.0 + 1e-9 {
                    self.aslant += 1;
                    continue;
                }
                self.bores.push(Bore {
                    top: frame.place(*top),
                    diameter: hole.spec.diameter,
                    depth: hole.spec.depth.unwrap_or(hole.reach),
                    through: hole.spec.through,
                    head,
                    thread,
                });
            }
        }
    }

    /// `p` of the part as the program tells it.
    pub fn place(&self, p: DVec3) -> DVec3 {
        self.frame.place(p)
    }

    /// Is `other` the same body, lying the same way with the same zero?
    pub fn is_as(&self, other: &Clamped) -> bool {
        let ends = [DVec3::ZERO, DVec3::X, DVec3::Y, DVec3::Z].map(|p| 100.0 * p);
        let near = |p: &DVec3| self.place(*p).distance(other.place(*p)) < 1e-6;
        Shape::ptr_eq(&self.shape, &other.shape) && ends.iter().all(near)
    }

    /// Still the shape there is?
    pub fn is_of(&self, cx: &Cx, face: &FaceName) -> bool {
        let now = cx.build.shape(face.feature);
        now.is_some_and(|s| Shape::ptr_eq(s, &self.shape))
    }
}
