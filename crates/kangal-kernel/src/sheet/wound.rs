// SPDX-License-Identifier: AGPL-3.0-or-later
//! Areas of a bend's flat strip wound round its axis into solids.
//!
//! A point of the strip `u` from the support's tangent line lies at the turn
//! `u / (R + K·T)`, on one radius of the bend through the whole thickness. So
//! an edge across the bend becomes an arc, one along it a line; any other one
//! a spline on the inner and one on the outer cylinder, and the side between
//! them is ruled along the radii. Both splines are fitted at the same places,
//! which keeps the ruled face exactly on both of them.

use super::{outward, BendFrame, BendRecord, SheetError};
use crate::brep::{CoEdge, Face, Solid, Surface};
use crate::bspline::{BsplineCurve, BsplineSurface};
use crate::curve::{Circle, Curve, Line};
use crate::geom::{Frame, Plane};
use crate::profile::{arc_sweep, Loop, LoopKind, Region, Seg};
use crate::surface::Cylinder;
use crate::tol::LINEAR;
use glam::{DVec2, DVec3};
use std::f64::consts::PI;
use std::sync::Arc;

/// How far a fitted edge may lie off its place midway between its points.
const FIT: f64 = 0.1 * LINEAR;

/// An edge of the strip that strays less from a direction runs along it.
const STRAIGHT: f64 = 1e-8;

/// The most points an edge is fitted through.
const POINTS: usize = 1024;

/// One edge of an area: its place over `[0, 1]`, in turn and length along the
/// axis.
type Path<'a> = Box<dyn Fn(f64) -> DVec2 + 'a>;

struct Wound<'a> {
    frame: &'a BendFrame,
    /// The distances from the axis of the faces at the bottom and the top of
    /// the sheet.
    r: [f64; 2],
    out: Solid,
}

/// The `regions` of the strip of `bend`, in the plane coordinates of its
/// support, wound into the bend.
pub(super) fn wound(
    bend: &BendRecord,
    frame: &BendFrame,
    regions: &[Region],
) -> Result<Solid, SheetError> {
    let mut work = Wound {
        frame,
        r: [frame.offset, frame.offset + frame.thickness].map(|z| frame.r_of_z(z)),
        out: Solid::default(),
    };
    let [pa, pb] = bend.edge_points;
    let (o, e) = (outward(pa, pb), (pb - pa).normalize());
    let place = |p: DVec2| {
        let d = p - pa;
        DVec2::new(d.dot(o) / bend.neutral_radius(), d.dot(e))
    };
    for region in regions {
        let first = work.out.faces.len();
        let mut caps = [Vec::new(), Vec::new()];
        let rings = std::iter::once((&region.outer, false));
        for (ring, hole) in rings.chain(region.holes.iter().map(|h| (h, true))) {
            let [bottom, top] = work.ring(&paths(ring, hole, &place))?;
            caps[0].push(bottom);
            caps[1].push(top);
        }
        let [bottom, top] = caps;
        work.cap(0, bottom);
        work.cap(1, top);
        let faces = (first..work.out.faces.len()).collect();
        work.out.add_lump(faces);
    }
    Ok(work.out)
}

/// The edges of a ring in order; one that closes on itself in two halves.
fn paths<'a>(ring: &'a Loop, hole: bool, place: &'a dyn Fn(DVec2) -> DVec2) -> Vec<Path<'a>> {
    let halves = |f: Path<'a>| -> Vec<Path<'a>> {
        let f = std::rc::Rc::new(f);
        let g = f.clone();
        vec![
            Box::new(move |t| f(0.5 * t)),
            Box::new(move |t| g(0.5 + 0.5 * t)),
        ]
    };
    if let LoopKind::Circle { center, radius } = ring.kind {
        // The material lies to the left: clockwise round a hole.
        let turn = if hole { -2.0 } else { 2.0 } * PI;
        return halves(Box::new(move |t| {
            place(center + DVec2::from_angle(turn * t) * radius)
        }));
    }
    let n = ring.points.len();
    let mut out: Vec<Path<'a>> = Vec::new();
    for (i, seg) in ring.segs.iter().enumerate() {
        let (a, b) = (ring.points[i], ring.points[(i + 1) % n]);
        let path: Path<'a> = match seg {
            Seg::Line => Box::new(move |t| place(a.lerp(b, t))),
            Seg::Arc {
                center,
                radius,
                ccw,
            } => {
                let sweep = match ccw {
                    true => arc_sweep(*center, a, b),
                    false => -arc_sweep(*center, b, a),
                };
                let from = (a - *center).to_angle();
                Box::new(move |t| {
                    // The ends are the corners themselves.
                    if t <= 0.0 {
                        place(a)
                    } else if t >= 1.0 {
                        place(b)
                    } else {
                        place(*center + DVec2::from_angle(from + sweep * t) * *radius)
                    }
                })
            }
            Seg::Spline { curve, reversed } => {
                let [t0, t1] = curve.domain();
                let (t0, t1) = if *reversed { (t1, t0) } else { (t0, t1) };
                Box::new(move |t| place(curve.eval(t0 + (t1 - t0) * t)))
            }
        };
        if n == 1 {
            out.extend(halves(path));
        } else {
            out.push(path);
        }
    }
    out
}

impl Wound<'_> {
    fn at(&self, side: usize, q: DVec2) -> DVec3 {
        self.frame.point(q.x, self.r[side], q.y)
    }

    /// The direction away from the axis at turn `phi`, and the one of growing
    /// turn.
    fn around(&self, phi: f64) -> [DVec3; 2] {
        let (f, (s, c)) = (self.frame, phi.sin_cos());
        [f.s * s - f.n * (f.sgn * c), f.s * c + f.n * (f.sgn * s)]
    }

    /// The sides along a ring; returns its loops on the bottom and the top.
    fn ring(&mut self, paths: &[Path]) -> Result<[Vec<CoEdge>; 2], SheetError> {
        let n = paths.len();
        let corners: Vec<[usize; 2]> = (paths.iter())
            .map(|p| [0, 1].map(|side| self.out.add_vertex(self.at(side, p(0.0)))))
            .collect();
        let up: Vec<usize> = (corners.iter())
            .map(|&[a, b]| {
                let (p, q) = (self.out.vertices[a], self.out.vertices[b]);
                let line = Curve::Line(Line::through(p, q));
                self.out.add_edge(line, [0.0, p.distance(q)], a, b, false)
            })
            .collect();
        let mut loops = [Vec::new(), Vec::new()];
        for (i, path) in paths.iter().enumerate() {
            let j = (i + 1) % n;
            let ends = [corners[i], corners[j]];
            let ([bottom, top], surface) = self.side(path, ends)?;
            let turned = |c: CoEdge| CoEdge {
                reversed: !c.reversed,
                ..c
            };
            self.out.add_face(
                surface,
                false,
                vec![vec![
                    bottom,
                    CoEdge::fwd(up[j]),
                    turned(top),
                    CoEdge::rev(up[i]),
                ]],
            );
            loops[0].push(turned(bottom));
            loops[1].push(top);
        }
        loops[0].reverse();
        Ok(loops)
    }

    /// The edges at the bottom and the top along one path, and the face
    /// between them, its normal to the right of the path.
    fn side(
        &mut self,
        path: &Path,
        ends: [[usize; 2]; 2],
    ) -> Result<([CoEdge; 2], Surface), SheetError> {
        let (a, b) = (path(0.0), path(1.0));
        let probe: Vec<DVec2> = (1..8).map(|k| path(k as f64 / 8.0)).collect();
        let runs = |of: &dyn Fn(DVec2) -> f64| {
            probe
                .iter()
                .chain([&b])
                .all(|q| (of(*q) - of(a)).abs() < STRAIGHT)
        };
        let axis = self.frame.e;
        let up = |w: &Self, q: DVec2| (w.at(1, q) - w.at(0, q)).normalize();
        if runs(&|q| q.x) {
            // Along the axis: a flat side between two lines.
            let edges = [0, 1].map(|side| {
                let (v, w) = (ends[0][side], ends[1][side]);
                let (p, q) = (self.out.vertices[v], self.out.vertices[w]);
                let line = Curve::Line(Line::through(p, q));
                CoEdge::fwd(self.out.add_edge(line, [0.0, p.distance(q)], v, w, false))
            });
            let plane = Plane {
                origin: self.at(0, a),
                x: axis * (b.y - a.y).signum(),
                y: up(self, a),
            };
            return Ok((edges, Surface::Plane(plane)));
        }
        let forth = (b.x - a.x).signum();
        if runs(&|q| q.y) {
            // Square to the axis: a flat side between two arcs.
            let (lo, hi) = if forth > 0.0 { (0, 1) } else { (1, 0) };
            let [x, y] = self.around(a.x.min(b.x));
            let center = self.frame.origin + self.frame.n * self.frame.za + axis * a.y;
            let edges = [0, 1].map(|side| {
                let circle = Curve::Circle(Circle {
                    center,
                    x,
                    y,
                    radius: self.r[side],
                });
                let range = [0.0, (b.x - a.x).abs()];
                let (v, w) = (ends[lo][side], ends[hi][side]);
                let edge = self.out.add_edge(circle, range, v, w, false);
                CoEdge {
                    edge,
                    reversed: forth < 0.0,
                }
            });
            let plane = Plane {
                origin: self.at(0, a),
                x: self.around(a.x)[1] * forth,
                y: up(self, a),
            };
            return Ok((edges, Surface::Plane(plane)));
        }
        let [low, high] = self.fitted(path)?;
        let points = low.points().iter().zip(high.points());
        let points: Vec<DVec3> = points.flat_map(|(p, q)| [*p, *q]).collect();
        let surface = BsplineSurface::new(
            [low.degree(), 1],
            [low.knots().to_vec(), vec![0.0, 0.0, 1.0, 1.0]],
            [low.points().len(), 2],
            points,
            None,
        )
        .map_err(|_| NOT_FITTED)?;
        let mut edges = Vec::with_capacity(2);
        for (side, curve) in [low, high].into_iter().enumerate() {
            let (v, w) = (ends[0][side], ends[1][side]);
            let curve = Curve::Bspline(Arc::new(curve));
            edges.push(CoEdge::fwd(self.out.add_edge(
                curve,
                [0.0, 1.0],
                v,
                w,
                false,
            )));
        }
        Ok(([edges[0], edges[1]], Surface::Bspline(Arc::new(surface))))
    }

    /// A path on the bottom and on the top cylinder, through the same places.
    fn fitted(&self, path: &Path) -> Result<[BsplineCurve; 2], SheetError> {
        let mut n = 8;
        while n <= POINTS {
            if crate::interrupt::stopped() {
                break;
            }
            let ts: Vec<f64> = (0..=n).map(|k| k as f64 / n as f64).collect();
            let through = |side: usize| {
                let points: Vec<DVec3> = ts.iter().map(|t| self.at(side, path(*t))).collect();
                BsplineCurve::interpolate_at(&points, &ts, 3, false).map_err(|_| NOT_FITTED)
            };
            let made = [through(0)?, through(1)?];
            let near = |w: &[f64]| {
                let t = 0.5 * (w[0] + w[1]);
                let q = path(t);
                (0..2).all(|side| made[side].eval(t).distance(self.at(side, q)) <= FIT)
            };
            if ts.windows(2).all(near) {
                return Ok(made);
            }
            n *= 2;
        }
        Err(NOT_FITTED)
    }

    /// The round face at the bottom (0) or the top (1) of the sheet.
    fn cap(&mut self, side: usize, loops: Vec<Vec<CoEdge>>) {
        let f = self.frame;
        // The angle starts opposite the middle of the bend.
        let x = -self.around(0.5 * f.angle)[0];
        let cylinder = Cylinder {
            frame: Frame {
                origin: f.origin + f.n * f.za,
                x,
                y: f.e.cross(x),
                z: f.e,
            },
            radius: self.r[side],
        };
        // The outer face looks away from the axis, the inner one at it.
        let outer = self.r[side] > self.r[1 - side];
        self.out.faces.push(Face {
            surface: Surface::Cylinder(cylinder),
            reversed: !outer,
            loops,
        });
    }
}

const NOT_FITTED: SheetError =
    SheetError::Refused("an edge of the cutout cannot be wound round the bend");
