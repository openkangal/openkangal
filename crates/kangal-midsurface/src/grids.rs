// SPDX-License-Identifier: AGPL-3.0-or-later
//! Faces with four sides get a grid of cells with four corners from side to
//! side: rounds, bends, walls, pressed corners. That is where thin walls are
//! curved, and there even cells do with a tenth of the points.
//!
//! Opposite sides need as many pieces each. A side may be several edges, and an
//! edge belongs to two faces, so the numbers are raised in turns until all fit;
//! a face that does not come to rest is meshed like any other.

use crate::pairs::{worth, LEAST};
use glam::DVec3;
use kangal_geom::brep::{CoEdge, FaceId, Solid};
use kangal_volmesh::{Bias, EdgeDivisions, SurfaceMesh};
use std::collections::BTreeSet;

/// The edges of a face from corner to corner, anticlockwise seen from outside.
#[derive(Clone, Debug)]
pub(crate) struct FourSided {
    pub face: FaceId,
    pub sides: [Vec<CoEdge>; 4],
}

/// Which way an edge goes at one of its ends, along the loop.
fn direction(solid: &Solid, c: &CoEdge, at_end: bool) -> DVec3 {
    let e = &solid.edges[c.edge];
    let step = 1e-3 * (e.t1 - e.t0);
    let way = if at_end != c.reversed {
        e.eval(e.t1) - e.eval(e.t1 - step)
    } else {
        e.eval(e.t0 + step) - e.eval(e.t0)
    };
    if c.reversed {
        -way
    } else {
        way
    }
}

/// The four sides of a face whose rim turns by about a right angle four times
/// and goes on smoothly between.
pub(crate) fn four_sided(solid: &Solid, face: FaceId) -> Option<FourSided> {
    let own = &solid.faces[face];
    let [rim] = &own.loops[..] else { return None };
    let mut corners = Vec::new();
    for k in 0..rim.len() {
        // The corner before edge `k`.
        let before = &rim[(k + rim.len() - 1) % rim.len()];
        let (from, to) = (
            direction(solid, before, true),
            direction(solid, &rim[k], false),
        );
        let e = &solid.edges[rim[k].edge];
        let at = solid.vertices[if rim[k].reversed { e.end } else { e.start }];
        let normal = own.normal(own.surface.project(at));
        let turn = from.cross(to).dot(normal).atan2(from.dot(to)).to_degrees();
        match turn {
            t if t.abs() < 20.0 => {}
            t if (40.0..140.0).contains(&t) => corners.push(k),
            _ => return None,
        }
    }
    if corners.len() != 4 {
        return None;
    }
    let sides = [0, 1, 2, 3].map(|s| {
        let (from, to) = (corners[s], corners[(s + 1) % 4]);
        let count = (to + rim.len() - from) % rim.len();
        (0..count).map(|k| rim[(from + k) % rim.len()]).collect()
    });
    Some(FourSided { face, sides })
}

/// Pieces for the edges of these faces, starting from `counts` of a first
/// mesh, so that opposite sides fit; and the faces where they do. Edges in
/// `given` keep their number.
pub(crate) fn fitted(
    solid: &Solid,
    faces: Vec<FourSided>,
    mut counts: Vec<usize>,
    given: &BTreeSet<usize>,
) -> (Vec<FourSided>, Vec<EdgeDivisions>) {
    // Each round lifts the lower side of a face that does not fit.
    const ROUNDS: usize = 60;
    let length = |e: usize| {
        let e = &solid.edges[e];
        let at = |k: usize| e.eval(e.t0 + (e.t1 - e.t0) * k as f64 / 8.0);
        (0..8).map(|k| at(k).distance(at(k + 1))).sum::<f64>()
    };
    let lengths: Vec<f64> = (0..solid.edges.len()).map(length).collect();
    let first = counts.clone();
    let mut open = vec![true; faces.len()];
    for round in 0..2 * ROUNDS {
        let mut rests = true;
        for (n, f) in faces.iter().enumerate() {
            if !open[n] {
                continue;
            }
            for (one, two) in [(0, 2), (1, 3)] {
                let sum = |s: usize, counts: &[usize]| -> usize {
                    f.sides[s].iter().map(|c| counts[c.edge]).sum()
                };
                let (a, b) = (sum(one, &counts), sum(two, &counts));
                if a == b {
                    continue;
                }
                rests = false;
                let low = &f.sides[if a < b { one } else { two }];
                for _ in 0..a.abs_diff(b) {
                    let free = low.iter().map(|c| c.edge).filter(|e| !given.contains(e));
                    let longest = free.max_by(|a, b| {
                        let piece = |e: usize| lengths[e] / counts[e] as f64;
                        piece(*a).total_cmp(&piece(*b))
                    });
                    match longest {
                        Some(e) => counts[e] += 1,
                        None => open[n] = false,
                    }
                }
            }
        }
        if rests {
            break;
        }
        if round == ROUNDS {
            // Those with edges that kept growing are what does not rest.
            for (n, f) in faces.iter().enumerate() {
                let mut own = f.sides.iter().flatten();
                open[n] &= own.all(|c| counts[c.edge] <= 3 * first[c.edge] + 3);
            }
            counts = first.clone();
        }
    }
    let fits = |f: &FourSided| {
        let sum = |s: usize| f.sides[s].iter().map(|c| counts[c.edge]).sum::<usize>();
        sum(0) == sum(2) && sum(1) == sum(3)
    };
    let faces: Vec<FourSided> = (faces.into_iter().zip(open))
        .filter(|(f, open)| *open && fits(f))
        .map(|(f, _)| f)
        .collect();
    let edges: BTreeSet<usize> = (faces.iter())
        .flat_map(|f| f.sides.iter().flatten().map(|c| c.edge))
        .filter(|e| !given.contains(e))
        .collect();
    let divisions = edges.into_iter().map(|edge| EdgeDivisions {
        edge,
        count: counts[edge],
        bias: Bias::Even,
    });
    (faces, divisions.collect())
}

/// A grid between the four sides, in place of the triangles of the face.
struct Grid {
    face: FaceId,
    /// New points; their numbers go on from those of the skin.
    points: Vec<DVec3>,
    triangles: Vec<[u32; 3]>,
}

fn grid(solid: &Solid, skin: &SurfaceMesh, f: &FourSided) -> Option<Grid> {
    let side = |s: usize| {
        let mut out: Vec<u32> = Vec::new();
        for c in &f.sides[s] {
            let mut own = skin.edges[c.edge].clone();
            if c.reversed {
                own.reverse();
            }
            if out.last() == own.first() {
                out.pop();
            }
            out.extend(own);
        }
        out
    };
    // Low and high run along `i`, left and right along `j`.
    let [low, right, mut high, mut left] = [0, 1, 2, 3].map(side);
    high.reverse();
    left.reverse();
    if low.len() != high.len() || left.len() != right.len() || low.len() < 2 || left.len() < 2 {
        return None;
    }
    let (n, m) = (low.len() - 1, left.len() - 1);
    let at = |p: u32| skin.points[p as usize];
    let own = &solid.faces[f.face];
    let mut points = Vec::new();
    let mut id = vec![0u32; (n + 1) * (m + 1)];
    for j in 0..=m {
        for i in 0..=n {
            id[i + (n + 1) * j] = if j == 0 {
                low[i]
            } else if j == m {
                high[i]
            } else if i == 0 {
                left[j]
            } else if i == n {
                right[j]
            } else {
                // Between the sides, less what the corners count twice.
                let (s, t) = (i as f64 / n as f64, j as f64 / m as f64);
                let between = at(low[i]).lerp(at(high[i]), t) + at(left[j]).lerp(at(right[j]), s);
                let twice = at(low[0])
                    .lerp(at(low[n]), s)
                    .lerp(at(high[0]).lerp(at(high[n]), s), t);
                points.push(own.surface.closest(between - twice).1);
                (skin.points.len() + points.len() - 1) as u32
            };
        }
    }
    let mut all = skin.points.clone();
    all.extend(&points);
    let mut triangles = Vec::with_capacity(2 * n * m);
    for j in 0..m {
        for i in 0..n {
            let a = i + (n + 1) * j;
            let [a, b, c, d] = [id[a], id[a + 1], id[a + n + 2], id[a + n + 1]];
            let x = [a, b, c, d].map(|p| all[p as usize]);
            let middle = x.iter().sum::<DVec3>() / 4.0;
            let normal = own.normal(own.surface.project(middle));
            let up = (x[2] - x[0]).cross(x[3] - x[1]).normalize_or_zero();
            if up.dot(normal) < 0.5 || worth(&all, &[a, b, c, d]) < LEAST {
                return None;
            }
            triangles.extend([[a, b, c], [a, c, d]]);
        }
    }
    Some(Grid {
        face: f.face,
        points,
        triangles,
    })
}

/// Puts grids on these faces where they come out well. For each triangle of
/// the skin the one it makes a cell of a grid with.
pub(crate) fn lay(solid: &Solid, skin: &mut SurfaceMesh, on: &[FourSided]) -> Vec<Option<usize>> {
    let mut made = Vec::new();
    for f in on {
        if let Some(g) = grid(solid, skin, f) {
            skin.points.extend(&g.points);
            made.push(g);
        }
    }
    let gone: BTreeSet<FaceId> = made.iter().map(|g| g.face).collect();
    let old = std::mem::take(&mut skin.triangles);
    let faces = std::mem::take(&mut skin.faces);
    for (t, f) in old.into_iter().zip(faces) {
        if !gone.contains(&f) {
            skin.triangles.push(t);
            skin.faces.push(f);
        }
    }
    let mut with = vec![None; skin.triangles.len()];
    for g in made {
        for pair in g.triangles.chunks_exact(2) {
            let n = with.len();
            with.extend([Some(n + 1), Some(n)]);
            skin.triangles.extend(pair);
            skin.faces.extend([g.face; 2]);
        }
    }
    with
}
