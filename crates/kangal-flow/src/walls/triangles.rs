// SPDX-License-Identifier: AGPL-3.0-or-later
//! Walls made of triangles: the skin of a part as the program draws it, finer
//! if need be.
//!
//! On which side of the skin a point lies is told by the normal at the nearest
//! point: of the triangle, or the mean of those that meet at an edge or a
//! corner, weighted by their angles (Baerentzen & Aanaes). Where the skin has
//! an open rim, at an opening left out of it, it is taken to go on straight.

use super::tree::Tree;
use crate::region::{Nearest, Walls};
use crate::FlowError;
use glam::DVec3;
use std::collections::HashMap;

pub struct Triangles {
    points: Vec<DVec3>,
    triangles: Vec<Triangle>,
    /// By point.
    corner: Vec<DVec3>,
    tree: Tree,
    bounds: (DVec3, DVec3),
}

struct Triangle {
    at: [u32; 3],
    face: u32,
    normal: DVec3,
    /// At the sides 0-1, 1-2, 2-0.
    side: [DVec3; 3],
}

/// Where the nearest point of a triangle lies on it.
enum On {
    Middle,
    Side(usize),
    Corner(usize),
}

impl Triangles {
    /// `points` in m, may repeat; `faces`: the face of each triangle. The
    /// triangles turn anticlockwise seen from the fluid; with `flip` they are
    /// seen from the other side, as for the skin of a body of fluid.
    pub fn new(
        points: &[DVec3],
        triangles: &[[u32; 3]],
        faces: &[u32],
        flip: bool,
    ) -> Result<Triangles, FlowError> {
        if triangles.is_empty()
            || faces.len() != triangles.len()
            || !points.iter().all(|p| p.is_finite())
            || triangles
                .iter()
                .flatten()
                .any(|i| *i as usize >= points.len())
        {
            return Err(FlowError::BadInput("the triangles of the walls"));
        }
        let bounds = (triangles.iter().flatten())
            .fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |a, i| {
                (a.0.min(points[*i as usize]), a.1.max(points[*i as usize]))
            });
        let (points, same) = weld(points, (bounds.1 - bounds.0).length() * 1e-9);
        let mut out = Vec::new();
        for (t, face) in triangles.iter().zip(faces) {
            let mut at = t.map(|i| same[i as usize]);
            if flip {
                at.swap(1, 2);
            }
            let [a, b, c] = at.map(|i| points[i as usize]);
            if let Some(normal) = (b - a).cross(c - a).try_normalize() {
                out.push(Triangle {
                    at,
                    face: *face,
                    normal,
                    side: [normal; 3],
                });
            }
        }
        let corner = meet(&points, &mut out);
        let boxes: Vec<_> = (out.iter())
            .map(|t| {
                let [a, b, c] = t.at.map(|i| points[i as usize]);
                (a.min(b).min(c), a.max(b).max(c))
            })
            .collect();
        Ok(Triangles {
            tree: Tree::new(&boxes),
            points,
            triangles: out,
            corner,
            bounds,
        })
    }
}

impl Walls for Triangles {
    fn nearest(&self, p: DVec3) -> Nearest {
        let mut best = (f64::INFINITY, DVec3::ZERO, 0, On::Middle);
        self.tree.nearest(p, |i| {
            let t = &self.triangles[i as usize];
            let (q, on) = nearest_on(p, t.at.map(|i| self.points[i as usize]));
            let away = (p - q).length_squared();
            if away < best.0 || (away == best.0 && i < best.2) {
                best = (away, q, i, on);
            }
            best.0
        });
        let (away, point, i, on) = best;
        let t = &self.triangles[i as usize];
        let normal = match on {
            On::Middle => t.normal,
            On::Side(k) => t.side[k],
            On::Corner(k) => self.corner[t.at[k] as usize],
        };
        let distance = away.sqrt();
        Nearest {
            distance: if (p - point).dot(normal) < 0.0 {
                -distance
            } else {
                distance
            },
            point,
            face: t.face,
        }
    }

    fn bounds(&self) -> (DVec3, DVec3) {
        self.bounds
    }
}

/// Points closer than `tolerance` made one: the points, and which one each of
/// the given ones became.
fn weld(points: &[DVec3], tolerance: f64) -> (Vec<DVec3>, Vec<u32>) {
    let key = |p: DVec3| (p / (4.0 * tolerance)).floor().as_i64vec3().to_array();
    let mut seen: HashMap<[i64; 3], Vec<u32>> = HashMap::new();
    let mut out: Vec<DVec3> = Vec::new();
    let same = (points.iter())
        .map(|&p| {
            // A point beside the border of its box may have its twin beyond.
            for k in 0..8 {
                let step = DVec3::new((k & 1) as f64, (k >> 1 & 1) as f64, (k >> 2) as f64);
                let near = key(p + (step * 2.0 - 1.0) * tolerance);
                let twins = seen.get(&near).into_iter().flatten();
                for &i in twins {
                    if (out[i as usize] - p).length() <= tolerance {
                        return i;
                    }
                }
            }
            seen.entry(key(p)).or_default().push(out.len() as u32);
            out.push(p);
            out.len() as u32 - 1
        })
        .collect();
    (out, same)
}

/// The normals where triangles meet: sets those of the sides, gives those of
/// the points.
fn meet(points: &[DVec3], triangles: &mut [Triangle]) -> Vec<DVec3> {
    let ends = |t: &Triangle, k: usize| {
        let (a, b) = (t.at[k], t.at[(k + 1) % 3]);
        (a.min(b), a.max(b))
    };
    let mut sides: HashMap<(u32, u32), DVec3> = HashMap::new();
    let mut corner = vec![DVec3::ZERO; points.len()];
    for t in triangles.iter() {
        for k in 0..3 {
            *sides.entry(ends(t, k)).or_default() += t.normal;
            let [p, q, r] = [k, k + 1, k + 2].map(|k| points[t.at[k % 3] as usize]);
            corner[t.at[k] as usize] += t.normal * (q - p).angle_between(r - p);
        }
    }
    for t in triangles.iter_mut() {
        t.side = [0, 1, 2].map(|k| sides[&ends(t, k)]);
    }
    corner
}

/// The nearest point of a triangle (Ericson, *Real-Time Collision Detection*,
/// 5.1.5).
fn nearest_on(p: DVec3, [a, b, c]: [DVec3; 3]) -> (DVec3, On) {
    let (ab, ac) = (b - a, c - a);
    let (d1, d2) = (ab.dot(p - a), ac.dot(p - a));
    if d1 <= 0.0 && d2 <= 0.0 {
        return (a, On::Corner(0));
    }
    let (d3, d4) = (ab.dot(p - b), ac.dot(p - b));
    if d3 >= 0.0 && d4 <= d3 {
        return (b, On::Corner(1));
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return (a + ab * (d1 / (d1 - d3)), On::Side(0));
    }
    let (d5, d6) = (ab.dot(p - c), ac.dot(p - c));
    if d6 >= 0.0 && d5 <= d6 {
        return (c, On::Corner(2));
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return (a + ac * (d2 / (d2 - d6)), On::Side(2));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 >= d3 && d5 >= d6 {
        let t = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return (b + (c - b) * t, On::Side(1));
    }
    let sum = va + vb + vc;
    (a + ab * (vb / sum) + ac * (vc / sum), On::Middle)
}
