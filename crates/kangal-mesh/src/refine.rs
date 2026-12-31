// SPDX-License-Identifier: AGPL-3.0-or-later
//! Triangles kept within a distance of the surface (docs/design/
//! implicit-core.md §11.2, "Tolerance").
//!
//! Dual contouring puts every vertex on the surface, but a triangle
//! between vertices on two sides of a feature the grid cannot resolve (a
//! thin wall meeting a bore or a sleeve, two creases within one cell)
//! spans the gap: its middle lies up to half a cell off. [`refine`]
//! splits the longest edge of every triangle whose centre lies farther
//! than the distance asked for, at the edge's middle pulled onto the
//! surface, a few rounds; a split that would turn a triangle over is not
//! made.

use crate::body::{runs, Fans, MeshBody};
use glam::DVec3;
use kangal_implicit::{par, GradEval, Tape};

/// Triangles handed to one worker at a time.
const CHUNK: usize = 1024;

/// What [`refine`] did and measured.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Refined {
    /// Edges split.
    pub splits: usize,
    /// The largest first-order distance `|f| / |∇f|` at a triangle's
    /// centre, over all the triangles at the end.
    pub deviation: f64,
}

/// The first-order distance `|f| / |∇f|` of `p` from the surface (0 where
/// it cannot be told).
fn distance(ge: &mut GradEval, tape: &Tape, p: DVec3) -> f64 {
    let (v, g) = ge.eval(tape, p);
    let len = g.length();
    if v.is_finite() && len.is_finite() && len > 1e-12 {
        v.abs() / len
    } else {
        0.0
    }
}

/// The distance of every triangle's centre from the surface, on the cores.
fn centre_distances(mesh: &MeshBody, tape: &Tape) -> Vec<f64> {
    let n = mesh.triangles.len();
    par::map(n.div_ceil(CHUNK), GradEval::new, |ge, k| {
        mesh.triangles[k * CHUNK..((k + 1) * CHUNK).min(n)]
            .iter()
            .map(|t| match mesh.corners(t) {
                Some([a, b, c]) => distance(ge, tape, (a + b + c) / 3.0),
                None => 0.0,
            })
            .collect::<Vec<f64>>()
    })
    .concat()
}

/// `p` pulled onto the surface by a few Newton steps along the gradient,
/// never farther than `reach` from where it started.
fn onto_surface(ge: &mut GradEval, tape: &Tape, mut p: DVec3, reach: f64) -> DVec3 {
    let start = p;
    for _ in 0..4 {
        let (v, g) = ge.eval(tape, p);
        let g2 = g.length_squared();
        if !(v.is_finite() && g2.is_finite() && g2 > 1e-24) {
            break;
        }
        let next = p - g * (v / g2);
        if !next.is_finite() || next.distance(start) > reach {
            break;
        }
        p = next;
    }
    p
}

fn normal(a: DVec3, b: DVec3, c: DVec3) -> DVec3 {
    (b - a).cross(c - a)
}

/// The least height of a triangle.
fn height(a: DVec3, b: DVec3, c: DVec3) -> f64 {
    let longest = a.distance(b).max(b.distance(c)).max(c.distance(a));
    normal(a, b, c).length() / longest
}

/// Splits edges of `mesh`, a closed mesh of the zero set of `tape`, until
/// no triangle's centre lies farther than `within` from the surface or
/// `rounds` rounds are done: see the module docs. A split that would make a
/// triangle less than `apart` high (the separation of a finished mesh) is
/// left out. Returns what it did and the largest distance left, measured at
/// every triangle.
pub fn refine(mesh: &mut MeshBody, tape: &Tape, within: f64, apart: f64, rounds: usize) -> Refined {
    let mut out = Refined::default();
    let mut dist = centre_distances(mesh, tape);
    let mut ge = GradEval::new();
    for _ in 0..rounds {
        let mut far: Vec<(f64, u32)> = dist
            .iter()
            .enumerate()
            .filter(|(_, &d)| d > within)
            .map(|(t, &d)| (d, t as u32))
            .collect();
        if far.is_empty() {
            break;
        }
        // The farthest first: a split takes its neighbour across the edge.
        far.sort_by(|x, y| y.0.total_cmp(&x.0).then(x.1.cmp(&y.1)));
        let fans = Fans::new(mesh);
        let mut touched = vec![false; mesh.triangles.len()];
        let before = mesh.triangles.len();
        for (_, t) in far {
            if touched[t as usize] {
                continue;
            }
            let tri = mesh.triangles[t as usize];
            let Some(p) = mesh.corners(&tri) else {
                continue;
            };
            // The longest edge, `a → b`, and `c` opposite.
            let k = (0..3)
                .max_by(|&i, &j| {
                    let li = p[i].distance_squared(p[(i + 1) % 3]);
                    let lj = p[j].distance_squared(p[(j + 1) % 3]);
                    li.total_cmp(&lj)
                })
                .unwrap_or(0);
            let (a, b, c) = (tri[k], tri[(k + 1) % 3], tri[(k + 2) % 3]);
            let mut across = fans.of(a).iter().copied().filter(|&o| {
                o != t && (o as usize) < before && runs(mesh.triangles[o as usize], b, a)
            });
            let (Some(o), None) = (across.next(), across.next()) else {
                continue;
            };
            if touched[o as usize] {
                continue;
            }
            let other = mesh.triangles[o as usize];
            let Some(d) = (0..3)
                .find(|&i| other[i] == b && other[(i + 1) % 3] == a)
                .map(|i| other[(i + 2) % 3])
            else {
                continue;
            };
            let [pa, pb, pc, pd] = [a, b, c, d].map(|v| mesh.positions[v as usize]);
            let mid = (pa + pb) * 0.5;
            let m = onto_surface(&mut ge, tape, mid, 0.5 * pa.distance(pb));
            // None of the four new triangles may turn against the two
            // they replace.
            let (n1, n2) = (normal(pa, pb, pc), normal(pb, pa, pd));
            let ok = normal(pa, m, pc).dot(n1) > 0.0
                && normal(m, pb, pc).dot(n1) > 0.0
                && normal(pb, m, pd).dot(n2) > 0.0
                && normal(m, pa, pd).dot(n2) > 0.0
                && height(pa, m, pc) >= apart
                && height(m, pb, pc) >= apart
                && height(pb, m, pd) >= apart
                && height(m, pa, pd) >= apart;
            if !ok {
                continue;
            }
            let mi = mesh.positions.len() as u32;
            mesh.positions.push(m);
            mesh.triangles[t as usize] = [a, mi, c];
            mesh.triangles[o as usize] = [b, mi, d];
            mesh.triangles.push([mi, b, c]);
            mesh.triangles.push([mi, a, d]);
            touched[t as usize] = true;
            touched[o as usize] = true;
            out.splits += 1;
        }
        if mesh.triangles.len() == before {
            break;
        }
        // Measured again: the changed triangles and the new ones.
        dist.resize(mesh.triangles.len(), 0.0);
        let changed: Vec<usize> = (0..mesh.triangles.len())
            .filter(|&t| t >= before || touched[t])
            .collect();
        let values: Vec<f64> = par::map(changed.len().div_ceil(CHUNK), GradEval::new, |ge, k| {
            changed[k * CHUNK..((k + 1) * CHUNK).min(changed.len())]
                .iter()
                .map(|&t| match mesh.corners(&mesh.triangles[t]) {
                    Some([a, b, c]) => distance(ge, tape, (a + b + c) / 3.0),
                    None => 0.0,
                })
                .collect::<Vec<f64>>()
        })
        .concat();
        for (&t, v) in changed.iter().zip(values) {
            dist[t] = v;
        }
    }
    out.deviation = dist.iter().copied().fold(0.0, f64::max);
    out
}
