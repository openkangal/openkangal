// SPDX-License-Identifier: AGPL-3.0-or-later
//! The net a face is laid flat with: its triangles made small and even, every
//! corner on the face, those of its border on its edges.

use crate::along::Along;
use crate::brep::Solid;
use crate::tess::tessellate_with;
use crate::triangle::closest_on_triangle;
use glam::DVec3;
use std::collections::{HashMap, HashSet};

/// Steps over the size of the face.
const STEPS: f64 = 60.0;
/// Segments of a turn the triangles begin with.
const SEGMENTS: usize = 180;

#[derive(Clone, Debug)]
pub(super) struct Net {
    pub points: Vec<DVec3>,
    pub tris: Vec<[usize; 3]>,
    /// The size of the face and the length wanted of an edge.
    pub size: f64,
    pub step: f64,
    /// How far the triangles lie off the face.
    pub sag: f64,
}

pub(super) fn key(a: usize, b: usize) -> (usize, usize) {
    (a.min(b), a.max(b))
}

/// The triangle nearest `p`, the weights of its corners at the place of it
/// nearest `p`, and how far that is.
pub(super) fn near_on(
    tris: &[[usize; 3]],
    at: impl Fn(usize) -> DVec3,
    p: DVec3,
) -> (usize, DVec3, f64) {
    let mut best = (0, DVec3::X, f64::INFINITY);
    for (k, t) in tris.iter().enumerate() {
        let c = t.map(&at);
        let q = closest_on_triangle(p, c);
        let d = q.distance(p);
        if d < best.2 {
            let n = (c[1] - c[0]).cross(c[2] - c[0]);
            let all = n.length_squared().max(1e-300);
            let part = |a: DVec3, b: DVec3| (a - q).cross(b - q).dot(n) / all;
            let w = DVec3::new(part(c[1], c[2]), part(c[2], c[0]), part(c[0], c[1]));
            best = (k, w, d);
        }
    }
    best
}

impl Net {
    /// The net of the one face of `sheet`.
    pub fn of(sheet: &Solid) -> Option<Net> {
        let mesh = tessellate_with(sheet, SEGMENTS);
        let mut points: Vec<DVec3> = Vec::new();
        let mut known: HashMap<[i64; 3], usize> = HashMap::new();
        let mut tris = Vec::new();
        for t in &mesh.tris {
            let t = t.p.map(|p| {
                let k = (p * 1e6).round().to_array().map(|x| x as i64);
                *known.entry(k).or_insert_with(|| {
                    points.push(p);
                    points.len() - 1
                })
            });
            if t[0] != t[1] && t[1] != t[2] && t[2] != t[0] {
                tris.push(t);
            }
        }
        if tris.is_empty() {
            return None;
        }
        // Seen from the side the normal of the surface points to.
        if sheet.faces[0].reversed {
            tris.iter_mut().for_each(|t| t.swap(0, 1));
        }
        let (lo, hi) =
            (points.iter()).fold((points[0], points[0]), |(a, b), p| (a.min(*p), b.max(*p)));
        let size = lo.distance(hi);
        let mut net = Net {
            points,
            tris,
            size,
            step: size / STEPS,
            sag: 0.0,
        };
        net.refine(sheet);
        for _ in 0..6 {
            net.flip();
            net.smooth(sheet);
        }
        net.flip();
        let mut on = Along::new(&sheet.faces[0].surface);
        net.sag = (net.tris.iter())
            .map(|t| t.iter().map(|k| net.points[*k]).sum::<DVec3>() / 3.0)
            .map(|c| on.distance(c))
            .fold(0.0, f64::max)
            * 2.0;
        Some(net)
    }

    /// The triangles at every edge.
    pub fn edges(&self) -> HashMap<(usize, usize), Vec<usize>> {
        let mut out: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
        for (t, c) in self.tris.iter().enumerate() {
            for k in 0..3 {
                out.entry(key(c[k], c[(k + 1) % 3])).or_default().push(t);
            }
        }
        out
    }

    /// The edges with one triangle.
    pub fn borders(&self) -> HashSet<(usize, usize)> {
        let edges = self.edges();
        (edges.into_iter())
            .filter(|(_, t)| t.len() == 1)
            .map(|(e, _)| e)
            .collect()
    }

    /// The place of the net nearest `p`: triangle, weights, distance.
    pub fn place(&self, p: DVec3) -> (usize, DVec3, f64) {
        near_on(&self.tris, |k| self.points[k], p)
    }

    /// Halves long edges until none is much longer than the step.
    fn refine(&mut self, sheet: &Solid) {
        let surface = &sheet.faces[0].surface;
        for _ in 0..12 {
            let borders = self.borders();
            let mut middles: HashMap<(usize, usize), usize> = HashMap::new();
            let mut keys: Vec<(usize, usize)> = self.edges().into_keys().collect();
            keys.sort_unstable();
            for (a, b) in keys {
                let (p, q) = (self.points[a], self.points[b]);
                if p.distance(q) <= 1.4 * self.step {
                    continue;
                }
                let m = 0.5 * (p + q);
                let m = if borders.contains(&(a, b)) {
                    on_border(sheet, m)
                } else {
                    surface.closest(m).1
                };
                middles.insert((a, b), self.points.len());
                self.points.push(m);
            }
            if middles.is_empty() {
                break;
            }
            let mut out = Vec::with_capacity(2 * self.tris.len());
            for t in &self.tris {
                let m = [0, 1, 2].map(|k| middles.get(&key(t[k], t[(k + 1) % 3])).copied());
                split(*t, m, &self.points, &mut out);
            }
            self.tris = out;
        }
    }

    /// Turns edges whose opposite angles add up to more than half a turn.
    fn flip(&mut self) {
        for _ in 0..8 {
            let edges = self.edges();
            let mut keys: Vec<(usize, usize)> = edges.keys().copied().collect();
            keys.sort_unstable();
            let mut touched = HashSet::new();
            let mut turned = false;
            for e in keys {
                let [t, u] = edges[&e][..] else { continue };
                if touched.contains(&t) || touched.contains(&u) {
                    continue;
                }
                let other = |t: usize| self.tris[t].iter().position(|k| *k != e.0 && *k != e.1);
                let (Some(i), Some(j)) = (other(t), other(u)) else {
                    continue;
                };
                let (c, d) = (self.tris[t][i], self.tris[u][j]);
                let (a, b) = (self.tris[t][(i + 1) % 3], self.tris[t][(i + 2) % 3]);
                if edges.contains_key(&key(c, d)) {
                    continue;
                }
                let p = [a, b, c, d].map(|k| self.points[k]);
                let angle = |at: DVec3| (p[0] - at).angle_between(p[1] - at);
                if angle(p[2]) + angle(p[3]) <= std::f64::consts::PI + 1e-6 {
                    continue;
                }
                let normal = |x: DVec3, y: DVec3, z: DVec3| (y - x).cross(z - x);
                let was = normal(p[0], p[1], p[2]);
                let (n, m) = (normal(p[2], p[0], p[3]), normal(p[2], p[3], p[1]));
                if n.dot(was) <= 0.0 || m.dot(was) <= 0.0 {
                    continue;
                }
                self.tris[t] = [c, a, d];
                self.tris[u] = [c, d, b];
                touched.extend([t, u]);
                // Beside them the edges are no longer those of the list.
                turned = true;
            }
            if !turned {
                break;
            }
        }
    }

    /// Moves every inner corner to the middle of those beside it.
    fn smooth(&mut self, sheet: &Solid) {
        let surface = &sheet.faces[0].surface;
        let mut held = vec![false; self.points.len()];
        for (a, b) in self.borders() {
            held[a] = true;
            held[b] = true;
        }
        let mut sums = vec![(DVec3::ZERO, 0.0); self.points.len()];
        for t in &self.tris {
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                sums[a] = (sums[a].0 + self.points[b], sums[a].1 + 1.0);
                sums[b] = (sums[b].0 + self.points[a], sums[b].1 + 1.0);
            }
        }
        let to: Vec<DVec3> = (0..self.points.len())
            .map(|k| {
                if held[k] || sums[k].1 == 0.0 {
                    self.points[k]
                } else {
                    surface.closest(sums[k].0 / sums[k].1).1
                }
            })
            .collect();
        self.points = to;
    }
}

/// The place of the borders of the face nearest `p`.
fn on_border(sheet: &Solid, p: DVec3) -> DVec3 {
    let edges = sheet.faces[0].loops.iter().flatten();
    edges
        .map(|c| &sheet.edges[c.edge])
        .map(|e| e.eval(e.curve.project_in(p, e.t0, e.t1)))
        .min_by(|a, b| a.distance(p).total_cmp(&b.distance(p)))
        .unwrap_or(p)
}

/// Triangle `t` parted at the middles `m` of its edges 0-1, 1-2 and 2-0.
fn split(t: [usize; 3], m: [Option<usize>; 3], p: &[DVec3], out: &mut Vec<[usize; 3]>) {
    match m {
        [None, None, None] => out.push(t),
        [Some(a), Some(b), Some(c)] => {
            out.extend([[t[0], a, c], [a, t[1], b], [c, b, t[2]], [a, b, c]]);
        }
        _ => {
            // Turned so that the first edge is parted, and the last one is not.
            let k = (0..3).find(|&k| m[k].is_some() && m[(k + 2) % 3].is_none());
            let k = k.unwrap_or(0);
            let v = [t[k], t[(k + 1) % 3], t[(k + 2) % 3]];
            let Some(a) = m[k] else { return };
            match m[(k + 1) % 3] {
                None => out.extend([[v[0], a, v[2]], [a, v[1], v[2]]]),
                Some(b) => {
                    out.push([a, v[1], b]);
                    // The shorter way across the rest.
                    if p[a].distance(p[v[2]]) < p[v[0]].distance(p[b]) {
                        out.extend([[a, b, v[2]], [v[0], a, v[2]]]);
                    } else {
                        out.extend([[v[0], a, b], [v[0], b, v[2]]]);
                    }
                }
            }
        }
    }
}
