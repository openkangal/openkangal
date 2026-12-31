// SPDX-License-Identifier: AGPL-3.0-or-later
//! Simplify a sheet (the Join option "Simplify the result",
//! docs/design/join.md): coplanar faces that meet along an edge become one
//! face, and two straight edges that meet end to end on one line, with
//! nothing else at their common vertex and the same faces on both, become
//! one edge.
//!
//! Faces are merged across a shared edge when both are planar with the
//! same plane and facing the same side: the loops of the two faces are
//! spliced at the edge, and an edge left with both uses in one loop (a
//! slit) is taken out, splitting the loop. The loop with the largest area
//! is the outer one. The result is checked; a sheet that would not pass
//! [`check_sheet`] is given back unchanged.
//!
//! [`simplify`] leaves curved faces as they are. [`simplify_curved`] merges
//! those on one and the same surface too (the halves of a tube): where they
//! close round it, the last edge between them stays as its seam.

use crate::brep::{CoEdge, Edge, EdgeId, FaceId, Shell, Solid, VertexId};
use crate::check::check_sheet;
use crate::curve::{Curve, Line};
use crate::intersect::{coincident, Coincidence};
use crate::tol;
use glam::DVec3;

/// A simplified sheet and, for each of its faces, the face of the input it
/// grew from (the first of the faces merged into it).
#[derive(Clone, Debug, PartialEq)]
pub struct Simplified {
    pub body: Solid,
    pub faces: Vec<FaceId>,
}

/// Whether faces `a` and `b` lie on one plane and face the same side.
fn coplanar(s: &Solid, a: FaceId, b: FaceId) -> bool {
    let (Some(pa), Some(pb)) = (s.faces[a].plane(), s.faces[b].plane()) else {
        return false;
    };
    let (na, nb) = (pa.normal(), pb.normal());
    na.dot(nb) >= 1.0 - 1e-12 && (pb.origin - pa.origin).dot(na).abs() <= tol::LINEAR
}

/// Whether faces `a` and `b` lie on one curved surface, face the same side and
/// share edge `e` in their outer loops.
fn on_one_surface(s: &Solid, a: FaceId, b: FaceId, e: EdgeId) -> bool {
    let (fa, fb) = (&s.faces[a], &s.faces[b]);
    let outer = |f: FaceId| {
        let first = s.faces[f].loops.first();
        first.is_some_and(|l| l.iter().any(|ce| ce.edge == e))
    };
    let same = match coincident(&fa.surface, &fb.surface) {
        Some(Coincidence::Same) => fa.reversed == fb.reversed,
        Some(Coincidence::Opposite) => fa.reversed != fb.reversed,
        None => false,
    };
    same && outer(a) && outer(b)
}

/// Do the two uses of edge `e` follow each other in one loop: a slit that
/// ends inside the face?
fn dangles(loops: &[Vec<CoEdge>], e: EdgeId) -> bool {
    match uses(loops, e)[..] {
        [(l1, i), (l2, j)] if l1 == l2 => j == i + 1 || (i == 0 && j + 1 == loops[l1].len()),
        _ => false,
    }
}

/// Points along a loop, in its direction.
fn loop_points(s: &Solid, lp: &[CoEdge]) -> Vec<DVec3> {
    let mut pts = Vec::new();
    for ce in lp {
        let e = &s.edges[ce.edge];
        let n = if matches!(e.curve, Curve::Line(_)) {
            1
        } else {
            16
        };
        for k in 0..n {
            let t = k as f64 / n as f64;
            let t = if ce.reversed { 1.0 - t } else { t };
            pts.push(e.eval(e.t0 + (e.t1 - e.t0) * t));
        }
    }
    pts
}

/// The area of a loop about `normal` (Newell), positive counter-clockwise.
fn loop_area(s: &Solid, lp: &[CoEdge], normal: DVec3) -> f64 {
    let pts = loop_points(s, lp);
    let mut a = DVec3::ZERO;
    for k in 0..pts.len() {
        a += pts[k].cross(pts[(k + 1) % pts.len()]);
    }
    0.5 * a.dot(normal)
}

/// Where edge `e` is used in `loops`: (loop, position) of each use.
fn uses(loops: &[Vec<CoEdge>], e: EdgeId) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    for (l, lp) in loops.iter().enumerate() {
        for (i, ce) in lp.iter().enumerate() {
            if ce.edge == e {
                out.push((l, i));
            }
        }
    }
    out
}

/// Takes edge `e` out of `loops`, where it is used twice: two loops are
/// spliced into one, one loop is split in two (empty pieces dropped).
fn take_out(loops: &mut Vec<Vec<CoEdge>>, e: EdgeId) -> bool {
    let at = uses(loops, e);
    let [(l1, i1), (l2, i2)] = at[..] else {
        return false;
    };
    if l1 != l2 {
        let (a, b) = (loops[l1].clone(), loops[l2].clone());
        let mut merged: Vec<CoEdge> = a[..i1].to_vec();
        merged.extend_from_slice(&b[i2 + 1..]);
        merged.extend_from_slice(&b[..i2]);
        merged.extend_from_slice(&a[i1 + 1..]);
        loops[l1] = merged;
        loops.remove(l2);
    } else {
        let (i, j) = (i1.min(i2), i1.max(i2));
        let l = loops[l1].clone();
        let mut outer: Vec<CoEdge> = l[..i].to_vec();
        outer.extend_from_slice(&l[j + 1..]);
        let inner: Vec<CoEdge> = l[i + 1..j].to_vec();
        loops.remove(l1);
        loops.extend([outer, inner].into_iter().filter(|x| !x.is_empty()));
    }
    true
}

/// The sheet simplified (see the module notes), or the input itself when
/// nothing merges or the result would not be valid.
pub fn simplify(sheet: &Solid) -> Simplified {
    merged(sheet, false)
}

/// [`simplify`] with the curved faces on one surface merged too; without
/// them where that would not be valid.
pub fn simplify_curved(sheet: &Solid) -> Simplified {
    let all = merged(sheet, true);
    if all.body == *sheet {
        merged(sheet, false)
    } else {
        all
    }
}

fn merged(sheet: &Solid, curved: bool) -> Simplified {
    let unchanged = || Simplified {
        body: sheet.clone(),
        faces: (0..sheet.faces.len()).collect(),
    };
    let mut s = sheet.clone();
    let mut alive = vec![true; s.faces.len()];
    let mut gone_edge = vec![false; s.edges.len()];
    // The face of each co-edge, kept up to date as faces merge.
    let owner = |s: &Solid, alive: &[bool], e: EdgeId| -> Vec<FaceId> {
        (0..s.faces.len())
            .filter(|&f| alive[f])
            .flat_map(|f| {
                s.faces[f]
                    .loops
                    .iter()
                    .flatten()
                    .filter(move |ce| ce.edge == e)
                    .map(move |_| f)
            })
            .collect()
    };
    let mut changed = true;
    let mut any = false;
    while changed {
        changed = false;
        for e in 0..s.edges.len() {
            if gone_edge[e] || s.edges[e].seam {
                continue;
            }
            let users = owner(&s, &alive, e);
            let [a, b] = users[..] else { continue };
            if a != b && !coplanar(&s, a, b) && !(curved && on_one_surface(&s, a, b, e)) {
                continue;
            }
            if a != b {
                let moved = std::mem::take(&mut s.faces[b].loops);
                s.faces[a].loops.extend(moved);
                alive[b] = false;
            }
            // Inside a curved face a slit goes, and an edge the face meets
            // itself along is its seam.
            if a == b && s.faces[a].plane().is_none() {
                if !curved {
                    continue;
                }
                if !dangles(&s.faces[a].loops, e) {
                    s.edges[e].seam = true;
                    continue;
                }
            }
            let mut loops = std::mem::take(&mut s.faces[a].loops);
            let ok = take_out(&mut loops, e);
            s.faces[a].loops = loops;
            if !ok {
                return unchanged();
            }
            gone_edge[e] = true;
            changed = true;
            any = true;
        }
    }
    // The outer loop first.
    for f in 0..s.faces.len() {
        if !alive[f] {
            continue;
        }
        let Some(plane) = s.faces[f].plane() else {
            continue;
        };
        let n = plane.normal();
        let loops = &mut s.faces[f].loops;
        if loops.len() > 1 {
            let areas: Vec<f64> = loops.iter().map(|l| loop_area(sheet, l, n).abs()).collect();
            let outer = (0..loops.len())
                .max_by(|&i, &j| areas[i].total_cmp(&areas[j]))
                .unwrap_or(0);
            loops.swap(0, outer);
        }
    }
    // Straight edges end to end at a vertex of their own.
    any |= merge_lines(&mut s, &alive, &mut gone_edge);
    if !any {
        return unchanged();
    }
    let out = compact(&s, &alive, &gone_edge);
    if check_sheet(&out.body).is_err() {
        return unchanged();
    }
    out
}

/// Two line edges meeting at a vertex no other edge uses, on one line, used
/// by the same faces and one after the other in each of their loops, become
/// one edge (the first, made longer).
fn merge_lines(s: &mut Solid, alive: &[bool], gone: &mut [bool]) -> bool {
    let mut any = false;
    loop {
        let mut done = false;
        for v in 0..s.vertices.len() {
            let at: Vec<EdgeId> = (0..s.edges.len())
                .filter(|&e| !gone[e] && (s.edges[e].start == v || s.edges[e].end == v))
                .collect();
            let [e1, e2] = at[..] else { continue };
            let (a, b) = (&s.edges[e1], &s.edges[e2]);
            if a.is_closed() || b.is_closed() || a.seam || b.seam {
                continue;
            }
            let (Curve::Line(la), Curve::Line(lb)) = (&a.curve, &b.curve) else {
                continue;
            };
            if la.dir.cross(lb.dir).length() > 1e-9 {
                continue;
            }
            let far = |e: &Edge| -> VertexId {
                if e.start == v {
                    e.end
                } else {
                    e.start
                }
            };
            let (pa, pb) = (far(a), far(b));
            if pa == pb {
                continue;
            }
            // Each loop through e1 runs on to e2 (or comes from it).
            let mut fits = true;
            let mut users = 0;
            for f in (0..s.faces.len()).filter(|&f| alive[f]) {
                for lp in &s.faces[f].loops {
                    let n = lp.len();
                    for (i, ce) in lp.iter().enumerate() {
                        if ce.edge != e1 {
                            continue;
                        }
                        users += 1;
                        let next = lp[(i + 1) % n].edge;
                        let prev = lp[(i + n - 1) % n].edge;
                        if next != e2 && prev != e2 {
                            fits = false;
                        }
                    }
                    let n2 = lp.iter().filter(|ce| ce.edge == e2).count();
                    let n1 = lp.iter().filter(|ce| ce.edge == e1).count();
                    if n1 != n2 {
                        fits = false;
                    }
                }
            }
            if !fits || users == 0 {
                continue;
            }
            // e1 keeps its direction, now from its far end (or to it) past v.
            let (start, end) = if s.edges[e1].end == v {
                (s.edges[e1].start, pb)
            } else {
                (pb, s.edges[e1].end)
            };
            let (p, q) = (s.vertices[start], s.vertices[end]);
            let gap = s.edges[e1].gap.max(s.edges[e2].gap);
            s.edges[e1] = Edge {
                curve: Curve::Line(Line::through(p, q)),
                t0: 0.0,
                t1: p.distance(q),
                start,
                end,
                seam: false,
                gap,
            };
            for f in (0..s.faces.len()).filter(|&f| alive[f]) {
                for lp in &mut s.faces[f].loops {
                    lp.retain(|ce| ce.edge != e2);
                }
            }
            gone[e2] = true;
            any = true;
            done = true;
        }
        if !done {
            return any;
        }
    }
}

/// The faces, edges and vertices still used, renumbered.
fn compact(s: &Solid, alive: &[bool], gone: &[bool]) -> Simplified {
    let faces: Vec<FaceId> = (0..s.faces.len()).filter(|&f| alive[f]).collect();
    let mut edge_of = vec![usize::MAX; s.edges.len()];
    let mut edges = Vec::new();
    let mut vertex_of = vec![usize::MAX; s.vertices.len()];
    let mut vertices = Vec::new();
    let mut vertex = |v: VertexId, vertices: &mut Vec<DVec3>| {
        if vertex_of[v] == usize::MAX {
            vertex_of[v] = vertices.len();
            vertices.push(s.vertices[v]);
        }
        vertex_of[v]
    };
    for (e, edge) in s.edges.iter().enumerate() {
        if gone[e] {
            continue;
        }
        let used = faces
            .iter()
            .any(|&f| s.faces[f].loops.iter().flatten().any(|ce| ce.edge == e));
        if !used {
            continue;
        }
        let mut edge = edge.clone();
        edge.start = vertex(edge.start, &mut vertices);
        edge.end = vertex(edge.end, &mut vertices);
        edge_of[e] = edges.len();
        edges.push(edge);
    }
    let mut face_of = vec![usize::MAX; s.faces.len()];
    let new_faces = faces
        .iter()
        .enumerate()
        .map(|(k, &f)| {
            face_of[f] = k;
            let mut face = s.faces[f].clone();
            for lp in &mut face.loops {
                for ce in lp.iter_mut() {
                    ce.edge = edge_of[ce.edge];
                }
            }
            face
        })
        .collect();
    let shells = s
        .shells
        .iter()
        .map(|sh| Shell {
            faces: sh
                .faces
                .iter()
                .filter(|&&f| alive[f])
                .map(|&f| face_of[f])
                .collect(),
        })
        .filter(|sh| !sh.faces.is_empty())
        .collect();
    // A face merged into another left its shell; the faces of the merged
    // ones were always in the same shell (they share an edge).
    Simplified {
        body: Solid {
            vertices,
            edges,
            faces: new_faces,
            shells,
            lumps: Vec::new(),
        },
        faces,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Plane;
    use crate::profile::{Loop, Region};
    use crate::sew::{join, JoinOptions};
    use glam::DVec2;

    fn rect(x0: f64, x1: f64) -> Solid {
        let plane = Plane {
            origin: DVec3::ZERO,
            x: DVec3::X,
            y: DVec3::Y,
        };
        let pts = vec![
            DVec2::new(x0, 0.0),
            DVec2::new(x1, 0.0),
            DVec2::new(x1, 10.0),
            DVec2::new(x0, 10.0),
        ];
        let region = Region {
            outer: Loop::polygon(pts, vec![0, 1, 2, 3]),
            holes: Vec::new(),
        };
        crate::body::planar_sheet(&plane, &[region]).unwrap()
    }

    /// The arcs of a circle of radius 10 between `turns`, 20 high, joined.
    fn tube(turns: &[f64]) -> Solid {
        use crate::curve::Circle;
        let round = Curve::Circle(Circle {
            center: DVec3::ZERO,
            x: DVec3::X,
            y: DVec3::Y,
            radius: 10.0,
        });
        let parts: Vec<Solid> = (turns.windows(2))
            .map(|w| {
                let arc = [(round.clone(), [w[0], w[1]])];
                let made = crate::gsd_surface::extrude_curves(&arc, DVec3::Z, 0.0, 20.0);
                made.unwrap().0
            })
            .collect();
        let parts: Vec<&Solid> = parts.iter().collect();
        join(&parts, &JoinOptions::default()).unwrap().body
    }

    /// Two quarters become one half; two halves close to a tube with a seam.
    /// Without the option both stay as they are.
    #[test]
    fn the_parts_of_a_tube_become_one_face() {
        use std::f64::consts::{FRAC_PI_2, PI, TAU};
        for (turns, turn) in [([0.0, FRAC_PI_2, PI], PI), ([0.0, PI, TAU], TAU)] {
            let parts = tube(&turns);
            assert_eq!(parts.faces.len(), 2);
            assert_eq!(simplify(&parts).body, parts);
            let s = simplify_curved(&parts);
            assert_eq!(s.body.faces.len(), 1, "turned by {turn}");
            check_sheet(&s.body).unwrap();
            let area = crate::measure::sheet_properties(&s.body).unwrap().area;
            println!("turned by {turn}: area {area}");
            assert!((area - 10.0 * turn * 20.0).abs() < 1e-6);
            assert_eq!(s.body.edges.iter().any(|e| e.seam), turn == TAU);
        }
    }

    #[test]
    fn two_rectangles_side_by_side_become_one_face_of_four_edges() {
        let (a, b) = (rect(0.0, 10.0), rect(10.0, 30.0));
        let joined = join(&[&a, &b], &JoinOptions::default()).unwrap();
        assert_eq!(joined.body.faces.len(), 2);
        let s = simplify(&joined.body);
        assert_eq!(s.body.faces.len(), 1);
        assert_eq!(s.body.edges.len(), 4);
        assert_eq!(s.body.vertices.len(), 4);
        check_sheet(&s.body).unwrap();
        let area = crate::measure::sheet_properties(&s.body).unwrap().area;
        assert!((area - 300.0).abs() < 1e-9);
    }
}
