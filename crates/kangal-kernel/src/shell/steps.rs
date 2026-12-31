// SPDX-License-Identifier: AGPL-3.0-or-later
//! Step walls between tangent faces that move by different distances
//! (docs/design/shell.md §1.3).
//!
//! Two faces tangent along an edge that move by the same distance stay
//! tangent; moved by different distances they are parallel along the edge
//! and never meet. The offset then has a *step*: a wall standing on the old
//! edge, made of the common normals of the two faces there, from one moved
//! face to the other. This is how a shell opens through a face rounded into
//! its neighbours, how a wall gets thicker up to its round, and how a
//! thickness on one of several tangent faces ends.
//!
//! [`split`] changes the topology first, with everything still in its old
//! place: a step edge becomes two edges with a step face between them, and a
//! vertex on step edges becomes one vertex per moved height, joined by a
//! *riser* (an edge along the normal). The ordinary offset
//! ([`super::offset::rebuild`]) then finds the places of the new vertices
//! and edges, as for any other solid.
//!
//! A step ends where its edge ends: at a vertex where two step edges meet
//! their steps share the riser; where a step edge ends alone on a third face
//! (a side's round running out on the flat bottom), the riser lies in that
//! face.

use crate::brep::{CoEdge, EdgeId, FaceId, Solid, VertexId};
use crate::bspline::{BsplineSurface, FitTarget, KnotSpace, OFFSET_TOLERANCE};
use crate::curve::{Circle, Curve, Line};
use crate::geom::{Frame, Plane};
use crate::surface::{Cone, Cylinder, Surface};
use crate::tol;
use glam::{DVec2, DVec3};
use std::sync::Arc;

/// Directions closer than this are the same.
const SAME: f64 = 1e-9;

/// A solid with its step faces inserted, nothing moved yet.
pub(super) struct Stepped {
    /// The input's faces and edges keep their indices.
    pub solid: Solid,
    /// For every step face, the last faces of `solid`: the two input faces
    /// it stands between, the higher one (moved further out) first.
    pub steps: Vec<[FaceId; 2]>,
}

/// Why no step can be made at an edge.
pub(super) struct NoStep {
    pub edge: EdgeId,
    pub faces: [FaceId; 2],
}

/// One edge between two tangent faces with different distances.
struct Step {
    edge: EdgeId,
    /// The faces using the edge forwards and backwards.
    fwd: FaceId,
    back: FaceId,
}

/// An end of an edge: `true` its end, `false` its start.
type EdgeEnd = (EdgeId, bool);

/// The corner of a face loop at a vertex: the co-edges `at` and `at + 1`
/// (around) of loop `lp` meet there.
struct Corner {
    face: FaceId,
    lp: usize,
    at: usize,
    arrives: EdgeEnd,
    leaves: EdgeEnd,
}

/// Is the edge `e` between two faces that are tangent along it?
pub(crate) fn tangent_edge(solid: &Solid, e: EdgeId, a: FaceId, b: FaceId) -> bool {
    let edge = &solid.edges[e];
    let p = edge.eval(0.5 * (edge.t0 + edge.t1));
    let (na, nb) = (outward(solid, a, p), outward(solid, b, p));
    na.dot(nb) > 0.0 && na.cross(nb).length() < 1e-6
}

/// The outward normal of face `f` at its point `p`.
fn outward(solid: &Solid, f: FaceId, p: DVec3) -> DVec3 {
    let face = &solid.faces[f];
    face.normal(face.surface.project(p))
}

/// The edges between tangent faces whose distances differ.
fn step_edges(solid: &Solid, distances: &[f64]) -> Vec<Step> {
    let mut uses: Vec<[Option<FaceId>; 2]> = vec![[None; 2]; solid.edges.len()];
    for (f, face) in solid.faces.iter().enumerate() {
        for ce in face.loops.iter().flatten() {
            uses[ce.edge][ce.reversed as usize] = Some(f);
        }
    }
    uses.iter()
        .enumerate()
        .filter_map(|(edge, u)| {
            let [Some(fwd), Some(back)] = *u else {
                return None;
            };
            (fwd != back
                && !solid.edges[edge].seam
                && (distances[fwd] - distances[back]).abs() > tol::LINEAR
                && tangent_edge(solid, edge, fwd, back))
            .then_some(Step { edge, fwd, back })
        })
        .collect()
}

/// `solid` with a step face at every edge between tangent faces whose
/// `distances` (along the outward normals) differ; `None` when there is no
/// such edge.
pub(super) fn split(solid: &Solid, distances: &[f64]) -> Result<Option<Stepped>, NoStep> {
    let steps = step_edges(solid, distances);
    if steps.is_empty() {
        return Ok(None);
    }
    let mut out = solid.clone();
    let refuse = |s: &Step| NoStep {
        edge: s.edge,
        faces: [s.fwd, s.back],
    };
    // The second edge of every step, used by its `back` face.
    let mut twin = vec![None; solid.edges.len()];
    for s in &steps {
        let copy = solid.edges[s.edge].clone();
        out.edges.push(copy);
        twin[s.edge] = Some(out.edges.len() - 1);
        for ce in out.faces[s.back].loops.iter_mut().flatten() {
            if ce.edge == s.edge && ce.reversed {
                ce.edge = out.edges.len() - 1;
            }
        }
    }
    let mut vertices: Vec<VertexId> = steps
        .iter()
        .flat_map(|s| [solid.edges[s.edge].start, solid.edges[s.edge].end])
        .collect();
    vertices.sort_unstable();
    vertices.dedup();
    // The riser at each end of every step edge, and whether it runs from
    // the `fwd` side to the `back` side: `[start, end]`.
    let mut risers: Vec<[Option<CoEdge>; 2]> = vec![[None; 2]; solid.edges.len()];
    // Risers lying in a face, put into its loops at the end (an insertion
    // moves the co-edges after it).
    let mut inserts: Vec<(FaceId, usize, usize, CoEdge)> = Vec::new();
    for v in vertices {
        let first = steps
            .iter()
            .find(|s| solid.edges[s.edge].start == v || solid.edges[s.edge].end == v)
            .expect("the vertex ends a step edge");
        split_vertex(
            solid,
            v,
            distances,
            &twin,
            &mut out,
            &mut risers,
            &mut inserts,
        )
        .ok_or_else(|| refuse(first))?;
    }
    inserts.sort_by_key(|i| std::cmp::Reverse((i.0, i.1, i.2)));
    for (f, lp, at, ce) in inserts {
        out.faces[f].loops[lp].insert(at + 1, ce);
    }
    let mut made = Vec::new();
    for s in &steps {
        let [Some(at_start), Some(at_end)] = risers[s.edge] else {
            return Err(refuse(s));
        };
        let flip = |ce: CoEdge| CoEdge {
            reversed: !ce.reversed,
            ..ce
        };
        let e = &solid.edges[s.edge];
        let copy = twin[s.edge].expect("every step edge has a twin");
        // The step uses each edge against its face: `fwd`'s backwards,
        // `back`'s forwards. Round a closed edge both risers are one, the
        // seam.
        let loops = vec![vec![
            CoEdge::rev(s.edge),
            at_start,
            CoEdge::fwd(copy),
            flip(at_end),
        ]];
        let (df, db) = (distances[s.fwd], distances[s.back]);
        let surface = wall(solid, s, [df.min(db), df.max(db)]).ok_or_else(|| refuse(s))?;
        // The wall faces away from the higher side: `t × n` when that is
        // the face left of the edge.
        let p = e.eval(0.5 * (e.t0 + e.t1));
        let t = e.curve.d1(0.5 * (e.t0 + e.t1));
        let away = t.cross(outward(solid, s.fwd, p)) * (df - db).signum();
        let reversed = surface.normal(surface.project(p)).dot(away) < 0.0;
        let face = out.add_face(surface, reversed, loops);
        let shell = solid
            .shells
            .iter()
            .position(|sh| sh.faces.contains(&s.fwd))
            .ok_or_else(|| refuse(s))?;
        out.shells[shell].faces.push(face);
        made.push(if df > db {
            [s.fwd, s.back]
        } else {
            [s.back, s.fwd]
        });
    }
    Ok(Some(Stepped {
        solid: out,
        steps: made,
    }))
}

/// The loop corners of `solid` at vertex `v`, in their order around it.
fn corners_at(solid: &Solid, v: VertexId) -> Option<Vec<Corner>> {
    let mut found = Vec::new();
    for (face, f) in solid.faces.iter().enumerate() {
        for (lp, l) in f.loops.iter().enumerate() {
            for at in 0..l.len() {
                let (x, y) = (l[at], l[(at + 1) % l.len()]);
                let ex = &solid.edges[x.edge];
                if (if x.reversed { ex.start } else { ex.end }) == v {
                    found.push(Corner {
                        face,
                        lp,
                        at,
                        arrives: (x.edge, !x.reversed),
                        leaves: (y.edge, y.reversed),
                    });
                }
            }
        }
    }
    // Each corner leaves along the edge end the next one arrives on.
    let mut order = vec![found.pop()?];
    while !found.is_empty() {
        let last = order[order.len() - 1].leaves;
        let next = found.iter().position(|c| c.arrives == last)?;
        order.push(found.swap_remove(next));
    }
    (order[order.len() - 1].leaves == order[0].arrives).then_some(order)
}

/// Splits vertex `v` into one vertex per side of the step edges ending
/// there, joined by a riser. `None` when three or more steps end there, or
/// one ends where no face can hold its riser.
fn split_vertex(
    solid: &Solid,
    v: VertexId,
    distances: &[f64],
    twin: &[Option<EdgeId>],
    out: &mut Solid,
    risers: &mut [[Option<CoEdge>; 2]],
    inserts: &mut Vec<(FaceId, usize, usize, CoEdge)>,
) -> Option<()> {
    let mut corners = corners_at(solid, v)?;
    let n = corners.len();
    let is_step = |c: &Corner| twin[c.leaves.0].is_some();
    // Start right after a step edge.
    let cut = corners.iter().position(is_step)?;
    corners.rotate_left((cut + 1) % n);
    let cuts: Vec<usize> = (0..n).filter(|&i| is_step(&corners[i])).collect();
    let p = solid.vertices[v];
    // Corners `0..k` stay at `v`, the rest go to the new vertex; `held` is
    // the corner whose face holds the riser (its first edge at `v`).
    let (k, held) = match cuts[..] {
        [_] => {
            // The riser runs through the corner of the face that contains
            // the normal of the step best.
            let normal = outward(solid, corners[0].face, p);
            let tilt = |i: usize| outward(solid, corners[i].face, p).dot(normal).abs();
            let i = (1..n - 1).min_by(|&a, &b| tilt(a).total_cmp(&tilt(b)))?;
            if tilt(i) > 0.9 {
                return None;
            }
            (i, Some(i))
        }
        [first, _] => (first + 1, None),
        _ => return None,
    };
    let other = out.add_vertex(p);
    let set = |out: &mut Solid, (e, end): EdgeEnd| {
        if end {
            out.edges[e].end = other;
        } else {
            out.edges[e].start = other;
        }
    };
    // A step edge is used by two sides: its own edge goes with the face
    // using it forwards, its twin with the other.
    let fwd_at = |i: usize, arriving: bool| {
        // The corner arriving on an edge's end, or leaving from its start,
        // uses it forwards.
        let (_, end) = if arriving {
            corners[i].arrives
        } else {
            corners[i].leaves
        };
        end == arriving
    };
    for c in &corners[k..] {
        if twin[c.leaves.0].is_none() {
            set(out, c.leaves);
        }
    }
    let on_new = |i: usize| match held {
        Some(h) => i > h,
        None => i >= k,
    };
    for &c in &cuts {
        let next = (c + 1) % n;
        for (i, arriving) in [(c, false), (next, true)] {
            let (e, end) = if arriving {
                corners[i].arrives
            } else {
                corners[i].leaves
            };
            let own = if fwd_at(i, arriving) { e } else { twin[e]? };
            if on_new(i) {
                set(out, (own, end));
            }
        }
    }
    // The riser, from `v`'s side to the new vertex's.
    let (low, high) = (corners[0].face, corners[n - 1].face);
    let (d0, d1) = (
        distances[low],
        distances[match held {
            Some(_) => high,
            None => corners[k].face,
        }],
    );
    let normal = outward(solid, low, p);
    let riser = out.add_edge(
        Curve::Line(Line {
            origin: p + normal * d0,
            dir: normal * (d1 - d0).signum(),
        }),
        [0.0, (d1 - d0).abs()],
        v,
        other,
        false,
    );
    // Each step's riser runs from its `fwd` side to its `back` side.
    for &c in &cuts {
        let (e, end) = corners[c].leaves;
        let from_new = on_new(c) == fwd_at(c, false);
        let ce = if from_new {
            CoEdge::rev(riser)
        } else {
            CoEdge::fwd(riser)
        };
        risers[e][end as usize] = Some(ce);
    }
    // Both ends of one closed step edge: the riser closes its wall.
    out.edges[riser].seam =
        cuts.len() == 2 && corners[cuts[0]].leaves.0 == corners[cuts[1]].leaves.0;
    if let Some(h) = held {
        let c = &corners[h];
        inserts.push((c.face, c.lp, c.at, CoEdge::fwd(riser)));
    }
    Some(())
}

/// The wall of step `s`: the lines along the common normal of its faces
/// through its edge, exact for the plane, cylinder and cone cases, else
/// fitted from `span[0]` to `span[1]` along the normal.
fn wall(solid: &Solid, s: &Step, span: [f64; 2]) -> Option<Surface> {
    let e = &solid.edges[s.edge];
    let at = |t: f64| {
        let p = e.eval(t);
        (p, outward(solid, s.fwd, p))
    };
    let samples: Vec<(DVec3, DVec3)> = (0..=8)
        .map(|k| at(e.t0 + (e.t1 - e.t0) * k as f64 / 8.0))
        .collect();
    let (p0, n0) = samples[0];
    match &e.curve {
        Curve::Line(l) if samples.iter().all(|x| x.1.distance(n0) <= SAME) => {
            let y = (n0 - l.dir * n0.dot(l.dir)).try_normalize()?;
            return Some(Surface::Plane(Plane {
                origin: p0,
                x: l.dir,
                y,
            }));
        }
        // A planar spline under one height (the rim of a flat top).
        Curve::Spline(c)
            if samples
                .iter()
                .all(|x| x.1.cross(c.frame.z).length() <= SAME) =>
        {
            return Some(Surface::Extrusion(c.clone()));
        }
        Curve::Circle(c) => {
            if let Some(surface) = round_wall(c, &samples) {
                return Some(surface);
            }
        }
        _ => {}
    }
    // Along `u` the edge's own parameter, along `v` the normal; room past
    // both ends of the normal for the edges to land on.
    let room = 0.25 * (span[1] - span[0]);
    let closed = e.is_closed();
    let su = KnotSpace::uniform(3, e.t0, e.t1, 8, closed).ok()?;
    let sv = KnotSpace::uniform(1, span[0] - room, span[1] + room, 1, false).ok()?;
    let point = |uv: DVec2| {
        let (p, n) = at(uv.x);
        p + n * uv.y
    };
    let target = FitTarget {
        point: &point,
        weight: None,
    };
    let fit = BsplineSurface::approximate(&target, su, sv, OFFSET_TOLERANCE).ok()?;
    Some(Surface::Bspline(Arc::new(fit.surface)))
}

/// The wall on a circle whose normals keep one angle to its axis: a
/// cylinder, a plane or a cone.
fn round_wall(c: &Circle, samples: &[(DVec3, DVec3)]) -> Option<Surface> {
    let axis = c.normal();
    let parts = |(p, n): &(DVec3, DVec3)| {
        let radial = (*p - c.center) / c.radius;
        (n.dot(radial), n.dot(axis))
    };
    let (r0, a0) = parts(&samples[0]);
    let steady = samples.iter().all(|x| {
        let (r, a) = parts(x);
        let rest = x.1 - (x.0 - c.center) / c.radius * r - axis * a;
        (r - r0).abs() <= SAME && (a - a0).abs() <= SAME && rest.length() <= SAME
    });
    if !steady {
        return None;
    }
    let x = ((samples[0].0 - c.center) / c.radius).normalize();
    if a0.abs() <= SAME {
        return Some(Surface::Plane(Plane {
            origin: c.center,
            x,
            y: axis.cross(x),
        }));
    }
    let z = if r0.abs() <= SAME {
        axis
    } else {
        axis * (r0 * a0).signum()
    };
    let frame = Frame {
        origin: c.center,
        x,
        y: z.cross(x),
        z,
    };
    Some(if r0.abs() <= SAME {
        Surface::Cylinder(Cylinder {
            frame,
            radius: c.radius,
        })
    } else {
        Surface::Cone(Cone {
            frame,
            radius: c.radius,
            half_angle: r0.abs().atan2(a0.abs()),
        })
    })
}
