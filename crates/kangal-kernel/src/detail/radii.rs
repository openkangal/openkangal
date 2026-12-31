// SPDX-License-Identifier: AGPL-3.0-or-later
//! The fillets of a solid with their radii (docs/design/small-detail.md,
//! "Radii"): every round face that goes on smoothly at both long sides, also
//! one of a changing radius or along a free-form edge. The solid is read as it
//! stands, so one from a file has them like one drawn here.

use super::look::Look;
use super::strip::{is_one, round, HALF_TURN};
use crate::brep::{CoEdge, Edge, EdgeId, FaceId, Solid};
use crate::geom::Mesh;
use crate::surface::Surface;
use glam::{DVec2, DVec3};

/// Radii this near to each other are one, mm.
pub const EQUAL: f64 = 1e-3;

/// So many steps a side is read in.
const STEPS: usize = 16;

/// A section is an arc when its radius at both ends and in the middle differs
/// by no more than this share: files write arcs as curves that are only near.
const ARC: f64 = 0.01;

/// The middle of the arc lies along the normal of the face, but for the lean
/// of a radius that changes quickly (cosine).
const LEAN: f64 = 0.7;

/// One fillet: along one edge, or a chain of edges that go on smoothly.
#[derive(Clone, Debug, PartialEq)]
pub struct Fillet {
    pub faces: Vec<FaceId>,
    /// mm; as large as `most` for a constant radius.
    pub least: f64,
    pub most: f64,
}

impl Fillet {
    pub fn is_constant(&self) -> bool {
        self.most - self.least <= EQUAL
    }
}

/// The radius of one face.
#[derive(Clone, Copy)]
struct Round {
    least: f64,
    most: f64,
    /// The material lies outside the ball.
    hollow: bool,
}

/// The fillets of `solid`, in the order of their first faces.
pub fn fillets(solid: &Solid) -> Vec<Fillet> {
    // Areas are not asked for, so no display mesh is needed.
    let look = Look::new(solid, &Mesh::default());
    let n = solid.faces.len();
    let is_ball = |f: FaceId| matches!(solid.faces[f].surface, Surface::Sphere(_));
    // The ball in a corner belongs to the fillets that meet there: it takes
    // their colour, but it is none more and does not make one of them.
    let rounds: Vec<Option<Round>> = (0..n)
        .map(|f| if is_ball(f) { None } else { read(&look, f) })
        .collect();
    let mut run: Vec<Option<usize>> = vec![None; n];
    let mut out: Vec<Fillet> = Vec::new();
    for first in 0..n {
        let Some(r) = rounds[first].filter(|_| run[first].is_none()) else {
            continue;
        };
        let mut one = Fillet {
            faces: vec![first],
            least: r.least,
            most: r.most,
        };
        run[first] = Some(out.len());
        let mut k = 0;
        while k < one.faces.len() {
            let f = one.faces[k];
            for (e, g) in smooth_neighbours(&look, f) {
                let (Some(a), Some(b)) = (rounds[f], rounds[g]) else {
                    continue;
                };
                if run[g].is_none() && goes_on(solid, (f, a), (g, b), &solid.edges[e]) {
                    run[g] = Some(out.len());
                    one.faces.push(g);
                    one.least = one.least.min(b.least);
                    one.most = one.most.max(b.most);
                }
            }
            k += 1;
        }
        out.push(one);
    }
    for f in 0..n {
        let Surface::Sphere(ball) = &solid.faces[f].surface else {
            continue;
        };
        let of = smooth_neighbours(&look, f).into_iter().find_map(|(_, g)| {
            let r = rounds[g]?;
            let equal = |v: f64| (v - ball.radius).abs() <= EQUAL;
            run[g].filter(|_| equal(r.least) && equal(r.most))
        });
        if let Some(i) = of {
            out[i].faces.push(f);
        }
    }
    for one in &mut out {
        one.faces.sort_unstable();
    }
    out
}

/// The fillets of equal radius together, by number, the smallest first; those
/// of a changing radius stand apart from the constant ones.
pub fn by_radius(all: &[Fillet]) -> Vec<Vec<usize>> {
    let mut order: Vec<usize> = (0..all.len()).collect();
    order.sort_by(|a, b| {
        let (a, b) = (&all[*a], &all[*b]);
        (a.least.total_cmp(&b.least)).then(a.most.total_cmp(&b.most))
    });
    let mut rows: Vec<Vec<usize>> = Vec::new();
    for i in order {
        let is_like = |row: &Vec<usize>| {
            let (a, b) = (&all[row[0]], &all[i]);
            a.is_constant() == b.is_constant()
                && (a.least - b.least).abs() <= EQUAL
                && (a.most - b.most).abs() <= EQUAL
        };
        match rows.iter_mut().find(|r| is_like(r)) {
            Some(row) => row.push(i),
            None => rows.push(vec![i]),
        }
    }
    rows
}

/// The faces `f` runs into smoothly, each with the edge between.
fn smooth_neighbours(look: &Look, f: FaceId) -> Vec<(EdgeId, FaceId)> {
    let edges = look.solid.faces[f].loops.iter().flatten();
    edges
        .filter(|c| look.smooth[c.edge])
        .filter_map(|c| Some((c.edge, look.across(f, c.edge)?.face)))
        .collect()
}

/// Is `b` the same fillet as `a`, carried on over the edge `e` between them?
fn goes_on(solid: &Solid, (f, a): (FaceId, Round), (g, b): (FaceId, Round), e: &Edge) -> bool {
    let (least, most) = (a.least.max(b.least), a.most.min(b.most));
    if a.hollow != b.hollow || least > most + EQUAL {
        return false;
    }
    // A fillet that runs along another one touches it with its long side; one
    // that goes on does so across a section, an arc of its own radius.
    let across = arc_radius(e).is_some_and(|r| r >= least * (1.0 - ARC) && r <= most * (1.0 + ARC));
    across || is_one(&solid.faces[f].surface, &solid.faces[g].surface)
}

/// The radius of the circle through three points of `e`.
fn arc_radius(e: &Edge) -> Option<f64> {
    let [a, b, c] = [0.25, 0.5, 0.75].map(|t| e.eval(e.t0 + t * (e.t1 - e.t0)));
    let twice = (b - a).cross(c - a).length();
    let sides = a.distance(b) * b.distance(c) * c.distance(a);
    (twice > 1e-9 * sides.cbrt().powi(2)).then(|| sides / (2.0 * twice))
}

fn read(look: &Look, f: FaceId) -> Option<Round> {
    match &look.solid.faces[f].surface {
        Surface::Cylinder(_) | Surface::Torus(_) => {
            let (radius, hollow) = round(look, f)?;
            Some(Round {
                least: radius,
                most: radius,
                hollow,
            })
        }
        Surface::Cone(_) | Surface::Extrusion(_) | Surface::Sweep(_) | Surface::Bspline(_) => {
            // The section runs along one of the two parameters; where both
            // give arcs, the ball that rolled along has the smaller radius.
            let both = [0, 1].into_iter().filter_map(|way| sections(look, f, way));
            both.min_by(|a, b| a.most.total_cmp(&b.most))
        }
        Surface::Plane(_) | Surface::Sphere(_) => None,
    }
}

/// A long side of a face: points in its parameters, and the way out of the
/// material in the middle.
struct Side {
    at: Vec<DVec2>,
    normal: DVec3,
}

/// The radii of face `f` when its lines along parameter `way` are arcs from
/// one long side to the other.
fn sections(look: &Look, f: FaceId, way: usize) -> Option<Round> {
    let edges = look.solid.faces[f].loops.iter().flatten();
    let sides: Vec<Side> = edges
        .filter(|c| look.smooth[c.edge])
        .filter_map(|c| side(look, f, c, way))
        .collect();
    // The two that the normal turns most between.
    let mut widest: Option<(f64, &Side, &Side)> = None;
    for (i, a) in sides.iter().enumerate() {
        for b in &sides[..i] {
            let turn = a.normal.dot(b.normal).clamp(-1.0, 1.0).acos();
            if widest.is_none_or(|w| turn > w.0) {
                widest = Some((turn, a, b));
            }
        }
    }
    let (_, a, b) = widest.filter(|w| w.0 > 0.01 && w.0 < HALF_TURN)?;
    let mut out: Option<Round> = None;
    for (own, other) in [(a, b), (b, a)] {
        for p in &own.at {
            let (radius, hollow) = section(look, f, way, *p, other)?;
            let so_far = out.get_or_insert(Round {
                least: radius,
                most: radius,
                hollow,
            });
            if so_far.hollow != hollow {
                return None;
            }
            so_far.least = so_far.least.min(radius);
            so_far.most = so_far.most.max(radius);
        }
    }
    out
}

/// The side along `c`, when it runs across parameter `way` more than along it.
fn side(look: &Look, f: FaceId, c: &CoEdge, way: usize) -> Option<Side> {
    let surface = &look.solid.faces[f].surface;
    let e = &look.solid.edges[c.edge];
    let at = |t: f64| e.eval(e.t0 + t * (e.t1 - e.t0));
    let middle = at(0.5);
    let along = at(0.5 + 1e-4) - at(0.5 - 1e-4);
    let [u, v] = surface.d1(surface.project(middle));
    // `along` as a sum of the two derivatives.
    let (uu, uv, vv) = (u.dot(u), u.dot(v), v.dot(v));
    let whole = uu * vv - uv * uv;
    if !(whole > 1e-24) {
        return None;
    }
    let (du, dv) = (along.dot(u), along.dot(v));
    let parts = [
        ((du * vv - dv * uv) / whole).abs() * uu.sqrt(),
        ((dv * uu - du * uv) / whole).abs() * vv.sqrt(),
    ];
    (parts[1 - way] > parts[way]).then(|| Side {
        at: (0..=STEPS)
            .map(|k| surface.project(at(k as f64 / STEPS as f64)))
            .collect(),
        normal: look.outward(f, middle),
    })
}

/// The radius of the section through `p`, a point of one side, over to the
/// `other`, and whether the material lies outside it. `None`: it is no arc.
fn section(look: &Look, f: FaceId, way: usize, p: DVec2, other: &Side) -> Option<(f64, bool)> {
    let face = &look.solid.faces[f];
    let near = |q: &&DVec2| (q[1 - way] - p[1 - way]).abs();
    let there = (other.at.iter()).min_by(|a, b| near(a).total_cmp(&near(b)))?;
    let bend = |t: f64| -> Option<(f64, bool)> {
        let mut uv = p;
        uv[way] = p[way] + t * (there[way] - p[way]);
        let d1 = face.surface.d1(uv)[way];
        let d2 = face.surface.d2(uv)[2 * way];
        let speed = d1.length_squared();
        // The vector to the middle of the circle, over the radius squared.
        let inwards = (d2 - d1 * (d2.dot(d1) / speed)) / speed;
        let lean = inwards.normalize_or_zero().dot(face.normal(uv));
        let is_arc = speed > 1e-24 && inwards.length() > 1e-9 && lean.abs() >= LEAN;
        is_arc.then(|| (inwards.length().recip(), lean > 0.0))
    };
    let [a, m, b] = [bend(0.0)?, bend(0.5)?, bend(1.0)?];
    let is_as = |r: (f64, bool)| (r.0 - m.0).abs() <= ARC * m.0 && r.1 == m.1;
    (is_as(a) && is_as(b)).then_some(m)
}
