// SPDX-License-Identifier: AGPL-3.0-or-later
//! The mesh of a solid within a distance of its exact surfaces
//! (docs/design/view-display.md §7, "Smooth by itself").
//!
//! [`crate::tess::tessellate_with`] cuts every turn into the same number of
//! segments, whatever its radius. Here every edge and every direction of a
//! face gets the segments its own radius needs for the distance asked for.
//! Edges that have to be sampled alike for a face to be a regular grid (the
//! two circles of a cone, the caps of an extrusion) take the larger number
//! of them. The mesh is closed as every mesh is: the faces of an edge share
//! its samples.
//!
//! It is for drawing only. Picking, measures and files keep the mesh of the
//! body or its exact shape.

use crate::brep::{Edge, Solid};
use crate::curve::Curve;
use crate::geom::{Frame, Mesh};
use crate::steps::Steps;
use crate::surface::Surface;
use crate::trim::is_cut_short;
use crate::uv::sample_edge;
use crate::{tol, CIRCLE_SEGMENTS};
use glam::DVec3;
use std::f64::consts::PI;

/// The numbers of segments used. Steps between them are coarse, so that two
/// edges that need nearly the same get the same.
const LADDER: [usize; 19] = [
    8, 12, 16, 24, 32, 48, 64, 96, 128, 192, 256, 384, 512, 768, 1024, 1536, 2048, 3072, 4096,
];

/// Free-form faces get at least this many segments a turn.
const FREE: usize = 16;

/// How often a mesh of too many triangles is made again coarser.
pub(crate) const TRIES: usize = 4;

/// The segments a turn on `radius` needs to stay within `sag` of the circle.
pub fn segments_within(radius: f64, sag: f64) -> usize {
    on_ladder(exact_segments(radius, sag))
}

fn exact_segments(radius: f64, sag: f64) -> f64 {
    let part = sag / radius;
    if !part.is_finite() || part >= 1.0 {
        return 1.0;
    }
    // acos(1 - x) for small x, without losing its digits.
    PI / (2.0 * (part / 2.0).sqrt().asin())
}

/// The step of the ladder at or above `n`. A hair above a step stays on it:
/// equal radii that differ in the last digit have to come out equal.
fn on_ladder(n: f64) -> usize {
    let n = n * (1.0 - 1e-6);
    let at = LADDER.iter().find(|&&s| s as f64 >= n);
    *at.unwrap_or(&LADDER[LADDER.len() - 1])
}

/// The distance between a chord of `segments` a turn and its circle.
pub fn sagitta(radius: f64, segments: usize) -> f64 {
    2.0 * radius * (PI / (2.0 * segments.max(1) as f64)).sin().powi(2)
}

/// How far the samples of a curve stand off it at most, judged by how far
/// each sample stands off the line of its neighbours.
fn off_curve(edge: &Edge, samples: &[DVec3]) -> f64 {
    if let [a, b] = samples {
        let middle = edge.eval((edge.t0 + edge.t1) / 2.0);
        return off_chord(middle, *a, *b);
    }
    // A chord over two steps stands off four times as far as one over one.
    samples
        .windows(3)
        .map(|w| off_chord(w[1], w[0], w[2]) / 4.0)
        .fold(0.0, f64::max)
}

pub(crate) fn off_chord(p: DVec3, a: DVec3, b: DVec3) -> f64 {
    let ab = b - a;
    let t = match ab.length_squared() {
        l if l > 0.0 => ((p - a).dot(ab) / l).clamp(0.0, 1.0),
        _ => 0.0,
    };
    p.distance(a + ab * t)
}

/// The distance between an edge sampled with [`CIRCLE_SEGMENTS`] and its
/// curve.
fn edge_error(solid: &Solid, edge: &Edge) -> f64 {
    match &edge.curve {
        Curve::Line(_) => 0.0,
        Curve::Circle(c) => sagitta(c.radius, CIRCLE_SEGMENTS),
        Curve::Ellipse(e) => sagitta(e.a.max(e.b), CIRCLE_SEGMENTS),
        _ => {
            let error = off_curve(edge, &sample_edge(solid, edge, CIRCLE_SEGMENTS));
            if error.is_finite() {
                error
            } else {
                0.0
            }
        }
    }
}

/// The distances (mm) the parts of a mesh keep.
#[derive(Clone, Copy)]
pub(crate) struct Sags {
    /// Of circles, and of faces round their axis.
    pub round: f64,
    /// Of everything else that is bent.
    pub free: f64,
}

fn edge_segments(solid: &Solid, edge: &Edge, sags: Sags) -> usize {
    let sag = sags.free;
    match &edge.curve {
        Curve::Line(_) => LADDER[0],
        Curve::Circle(c) => segments_within(c.radius, sags.round),
        Curve::Ellipse(e) => segments_within(e.a.max(e.b), sags.round),
        // The distance falls with the square of the number of steps.
        _ => {
            let n = CIRCLE_SEGMENTS as f64 * (edge_error(solid, edge) / sag).sqrt();
            on_ladder(n).max(FREE)
        }
    }
}

/// The radii of a face of revolution: round its axis and across it (0 for a
/// straight direction). `rim` is the largest distance of its boundary from
/// the axis, which a cone has no other radius than.
fn radii(surface: &Surface, rim: impl Fn(&Frame) -> f64) -> Option<(Frame, f64, f64)> {
    Some(match surface {
        Surface::Cylinder(c) => (c.frame, c.radius, 0.0),
        Surface::Cone(c) => (c.frame, rim(&c.frame), 0.0),
        Surface::Sphere(s) => (s.frame, s.radius, s.radius),
        Surface::Torus(t) => (t.frame, rim(&t.frame).max(t.major), t.minor),
        _ => return None,
    })
}

/// Sets of things that take the largest number of any of them.
struct Alike {
    parent: Vec<usize>,
    need: Vec<usize>,
}

impl Alike {
    fn root(&mut self, mut k: usize) -> usize {
        while self.parent[k] != k {
            self.parent[k] = self.parent[self.parent[k]];
            k = self.parent[k];
        }
        k
    }

    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.root(a), self.root(b));
        if a != b {
            self.parent[b] = a;
            self.need[a] = self.need[a].max(self.need[b]);
        }
    }

    fn of(&mut self, k: usize) -> usize {
        let k = self.root(k);
        self.need[k]
    }
}

/// The segments of every edge, and the steps of every face.
fn plan(solid: &Solid, sags: Sags) -> (Vec<usize>, Vec<Steps>) {
    let edges = solid.edges.len();
    let mut need: Vec<usize> = (solid.edges.iter())
        .map(|e| edge_segments(solid, e, sags))
        .collect();
    // After the edges, two directions for every face.
    need.resize(edges + 2 * solid.faces.len(), LADDER[0]);
    let mut alike = Alike {
        parent: (0..need.len()).collect(),
        need,
    };
    for (f, face) in solid.faces.iter().enumerate() {
        let [round, across] = [0, 1].map(|d| edges + 2 * f + d);
        let of_face = || face.loops.iter().flatten().map(|ce| ce.edge);
        // The boundary's own points: a torus may show its inside only.
        let rim = |frame: &Frame| {
            let off_axis = |p: DVec3| {
                let l = frame.to_local(p);
                l.x.hypot(l.y)
            };
            of_face()
                .flat_map(|e| {
                    let e = &solid.edges[e];
                    [0.0, 0.25, 0.5, 0.75, 1.0].map(|k| e.eval(e.t0 + (e.t1 - e.t0) * k))
                })
                .map(off_axis)
                .fold(0.0, f64::max)
        };
        match &face.surface {
            Surface::Plane(_) => {}
            Surface::Extrusion(_) | Surface::Sweep(_) | Surface::Bspline(_) => {
                let caps = matches!(face.surface, Surface::Extrusion(_));
                for e in of_face() {
                    match solid.edges[e].curve {
                        Curve::Line(_) => {}
                        Curve::Spline(_) if caps => alike.join(round, e),
                        // Its own number stays its own.
                        _ => {
                            let n = alike.of(e);
                            let root = alike.root(round);
                            alike.need[root] = alike.need[root].max(n);
                        }
                    }
                }
            }
            surface => {
                let Some((frame, r, s)) = radii(surface, rim) else {
                    continue;
                };
                // A ball is bent both ways: its triangles go with one over
                // the distance, as those of a free-form face do.
                let ball = matches!(surface, Surface::Sphere(_));
                let turn = if ball { sags.free } else { sags.round };
                for (node, radius, sag) in [(round, r, turn), (across, s, sags.free)] {
                    if radius > 0.0 {
                        alike.need[node] = segments_within(radius, sag);
                    }
                }
                for e in of_face() {
                    let Curve::Circle(c) = &solid.edges[e].curve else {
                        continue;
                    };
                    let off = c.center - frame.origin;
                    let off = (off - frame.z * off.dot(frame.z)).length();
                    if c.normal().cross(frame.z).length() < 1e-6 && off < tol::LINEAR.max(1e-6 * r)
                    {
                        alike.join(round, e);
                    } else if s > 0.0 && (c.radius - s).abs() < tol::LINEAR.max(1e-9 * s) {
                        alike.join(across, e);
                    }
                }
            }
        }
    }
    let of_edges = (0..edges).map(|e| alike.of(e)).collect();
    let of_faces = (0..solid.faces.len())
        .map(|f| {
            let [u, v] = [0, 1].map(|d| alike.of(edges + 2 * f + d));
            let surface = &solid.faces[f].surface;
            let sag = Some(match surface {
                Surface::Cylinder(_) | Surface::Cone(_) => sags.round,
                _ => sags.free,
            });
            match surface {
                Surface::Sphere(_) | Surface::Torus(_) => Steps { u, v, sag },
                _ => {
                    let n = u.max(FREE);
                    Steps { u: n, v: n, sag }
                }
            }
        })
        .collect();
    (of_edges, of_faces)
}

/// A mesh, and how far it stands off the exact shape, mm.
pub struct Within {
    pub mesh: Mesh,
    pub sag: f64,
}

/// Triangles of `solid` whose edges and faces stand no farther than about
/// `sag` (mm) from the exact ones, of about `most` triangles at the most:
/// where more would be needed, by all or by one face, they stand farther off.
pub fn tessellate_within(solid: &Solid, sag: f64, most: usize) -> Within {
    let mut sag = sag.max(tol::LINEAR);
    let even = |sag: f64| {
        once(
            solid,
            Sags {
                round: sag,
                free: sag,
            },
            None,
        )
    };
    let mut mesh = even(sag);
    for _ in 1..TRIES {
        let cut_short = is_cut_short(&mesh);
        if mesh.tris.len() <= most && !cut_short {
            break;
        }
        // On doubly curved faces the triangles go with one over the
        // distance, on the others with one over its root.
        let times = 2.0 * mesh.tris.len() as f64 / most.max(1) as f64;
        sag *= if cut_short { times.max(2.0) } else { times };
        mesh = even(sag);
    }
    Within { mesh, sag }
}

/// What takes samples out of those of an edge.
type Thinner = fn(&Edge, Vec<DVec3>, f64) -> Vec<DVec3>;

/// The mesh that keeps `sags`, its edges as `thinner` leaves them.
pub(crate) fn once(solid: &Solid, sags: Sags, thinner: Option<Thinner>) -> Mesh {
    let (edges, faces) = plan(solid, sags);
    let slow = |e: &&Edge| matches!(e.curve, Curve::Intersection(_));
    let slow = solid.edges.iter().filter(slow).take(4).count() > 3;
    let mut samples = crate::parallel::map_if(slow, solid.edges.len(), |e| {
        let edge = &solid.edges[e];
        let points = sample_edge(solid, edge, edges[e]);
        match thinner {
            Some(thin) => thin(edge, points, sags.free),
            None => points,
        }
    });
    crate::close_edges::part_in_faces(solid, &mut samples);
    let tris = crate::tess::face_triangles_by(solid, &samples, &|f| faces[f]);
    crate::tess::collected(solid, &samples, tris)
}

/// How far the mesh of the update ([`crate::tess::tessellate`]) stands off
/// the exact shape at most: 0 for a body of planes and lines, which no finer
/// mesh makes smoother.
pub fn own_error(solid: &Solid) -> f64 {
    let edges = (solid.edges.iter()).map(|e| edge_error(solid, e));
    let faces = solid.faces.iter().map(|face| match &face.surface {
        Surface::Plane(_) => 0.0,
        Surface::Cylinder(c) => sagitta(c.radius, CIRCLE_SEGMENTS),
        Surface::Sphere(s) => sagitta(s.radius, CIRCLE_SEGMENTS),
        Surface::Torus(t) => sagitta(t.major + t.minor, CIRCLE_SEGMENTS),
        // The widest place of a cone is on its boundary.
        Surface::Cone(_) => 0.0,
        // A free-form face may bulge between its edges.
        Surface::Extrusion(_) | Surface::Sweep(_) | Surface::Bspline(_) => {
            let points = face.loops.iter().flatten().flat_map(|ce| {
                let e = &solid.edges[ce.edge];
                [solid.vertices[e.start], e.eval((e.t0 + e.t1) / 2.0)]
            });
            let none = (DVec3::INFINITY, DVec3::NEG_INFINITY);
            let (lo, hi) = points.fold(none, |(lo, hi), p| (lo.min(p), hi.max(p)));
            let half = (hi - lo).length() / 2.0;
            sagitta(if half.is_finite() { half } else { 0.0 }, CIRCLE_SEGMENTS)
        }
    });
    edges.chain(faces).fold(0.0, f64::max)
}

#[cfg(test)]
#[path = "tess_within_tests.rs"]
mod tests;
