// SPDX-License-Identifier: AGPL-3.0-or-later
//! A net of small triangles over the skin, with the height of the solid at each
//! of its points.

use super::heights::{Heights, Reach};
use crate::area::Area;
use crate::error::LayupError;
use crate::skin::{Skin, Spot};
use glam::DVec3;
use kangal_kernel::{interrupt, parallel, tess};
use std::collections::{HashMap, HashSet};

/// As many points a net has at most; a larger skin gets a wider one.
const MOST: f64 = 60_000.0;

/// Points of a net of the width 1 over the area 1: halved edges are shorter
/// than they need be.
const DENSITY: f64 = 2.5;

/// The heights at the rim are asked this far inside, mm: along the rim the rays
/// run in the side walls. A contour nearer to the rim than this is the rim.
pub(super) const RIM: f64 = 0.05;

/// So close to the rim a place on it is asked for the end of a contour, mm.
const BESIDE: f64 = 2e-5;

/// Points that stand for the same one, mm.
const SAME: f64 = 1e-5;

pub(super) struct Node {
    pub spot: Spot,
    /// Into the skin from its rim, unit length; zero away from the rim.
    pub inward: DVec3,
    /// Where the height is asked.
    pub asked: Spot,
    pub reach: Reach,
}

pub(super) struct Grid {
    pub nodes: Vec<Node>,
    /// Anticlockwise seen from the top.
    pub tris: Vec<[usize; 3]>,
    /// Edges of the rim, the skin to their left.
    pub rim: HashSet<(usize, usize)>,
    /// Longest edge, mm.
    pub width: f64,
}

/// The points and triangles alone.
struct Mesh {
    points: Vec<(DVec3, usize)>,
    tris: Vec<[usize; 3]>,
}

fn welded(skin: &Skin) -> Mesh {
    let raw = tess::tessellate(skin.sheet());
    let mut known: HashMap<[i64; 3], usize> = HashMap::new();
    let mut out = Mesh {
        points: Vec::new(),
        tris: Vec::new(),
    };
    for t in &raw.tris {
        let ids = t.p.map(|p| {
            let key = (p / SAME).round().to_array().map(|c| c as i64);
            *known.entry(key).or_insert_with(|| {
                out.points.push((p, t.face as usize));
                out.points.len() - 1
            })
        });
        if ids[0] == ids[1] || ids[1] == ids[2] || ids[2] == ids[0] {
            continue;
        }
        let up = (t.p[1] - t.p[0]).cross(t.p[2] - t.p[0]).dot(t.normal) >= 0.0;
        out.tris
            .push(if up { ids } else { [ids[0], ids[2], ids[1]] });
    }
    out
}

fn rim_of(tris: &[[usize; 3]]) -> HashSet<(usize, usize)> {
    let mut out = HashSet::new();
    for t in tris {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            // The triangle beside it goes the other way.
            if !out.remove(&(b, a)) {
                out.insert((a, b));
            }
        }
    }
    out
}

/// Every edge longer than `width` halved, on the skin, until there is none.
fn halved(skin: &Skin, whole: &Area, mut mesh: Mesh, width: f64) -> Mesh {
    loop {
        let rim = rim_of(&mesh.tris);
        let mut middles: HashMap<(usize, usize), usize> = HashMap::new();
        for t in &mesh.tris {
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                let key = (a.min(b), a.max(b));
                let ((p, face), (q, _)) = (mesh.points[a], mesh.points[b]);
                if p.distance(q) <= width || middles.contains_key(&key) {
                    continue;
                }
                let spot = skin.at(0.5 * (p + q), Some(face));
                let on_rim = rim.contains(&(a, b)) || rim.contains(&(b, a));
                let near = whole.nearest(spot.point, spot.normal);
                let point = match near.filter(|_| on_rim) {
                    Some(near) => near.point,
                    None => spot.point,
                };
                mesh.points.push((point, spot.face));
                middles.insert(key, mesh.points.len() - 1);
            }
        }
        if middles.is_empty() || interrupt::stopped() {
            return mesh;
        }
        let mut tris = Vec::with_capacity(4 * mesh.tris.len());
        for t in &mesh.tris {
            let m = [0, 1, 2].map(|k| {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                middles.get(&(a.min(b), a.max(b))).copied()
            });
            split(*t, m, &mut tris);
        }
        mesh.tris = tris;
    }
}

/// A triangle with points in the middles of some of its edges; `m[k]` lies
/// between the corners `k` and `k + 1`.
fn split(t: [usize; 3], m: [Option<usize>; 3], out: &mut Vec<[usize; 3]>) {
    let count = m.iter().flatten().count();
    match count {
        0 => out.push(t),
        3 => {
            let [a, b, c] = m.map(|p| p.unwrap_or(0));
            out.extend([[t[0], a, c], [a, t[1], b], [c, b, t[2]], [a, b, c]]);
        }
        1 => {
            let k = (0..3).find(|k| m[*k].is_some()).unwrap_or(0);
            let (a, b, c) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
            let p = m[k].unwrap_or(a);
            out.extend([[a, p, c], [p, b, c]]);
        }
        _ => {
            // Turned so that the whole edge lies between the last two corners.
            let k = (0..3).find(|k| m[*k].is_none()).unwrap_or(0);
            let (a, b, c) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
            let (p, q) = (m[(k + 1) % 3].unwrap_or(b), m[(k + 2) % 3].unwrap_or(a));
            out.extend([[c, q, p], [a, b, p], [a, p, q]]);
        }
    }
}

impl Grid {
    /// `width`: the longest edge that is wanted, mm.
    pub fn new(heights: &Heights, whole: &Area, width: f64) -> Result<Grid, LayupError> {
        let skin = heights.skin;
        let mesh = welded(skin);
        let area: f64 = (mesh.tris.iter())
            .map(|t| {
                let [a, b, c] = t.map(|n| mesh.points[n].0);
                0.5 * (b - a).cross(c - a).length()
            })
            .sum();
        if !(area > 0.0) {
            return Err(LayupError::NoArea);
        }
        let width = width.max((DENSITY * area / MOST).sqrt());
        let mesh = halved(skin, whole, mesh, width);
        let rim = rim_of(&mesh.tris);
        let mut inward = vec![DVec3::ZERO; mesh.points.len()];
        for &(a, b) in &rim {
            let (p, q) = (mesh.points[a].0, mesh.points[b].0);
            let normal = skin.at(0.5 * (p + q), Some(mesh.points[a].1)).normal;
            let left = normal.cross(q - p).normalize_or_zero();
            inward[a] += left;
            inward[b] += left;
        }
        let nodes = parallel::map(mesh.points.len(), |n| -> Result<Node, LayupError> {
            let (p, face) = mesh.points[n];
            let inward = inward[n].normalize_or_zero();
            let spot = Spot {
                point: p,
                ..skin.at(p, Some(face))
            };
            let asked = match inward == DVec3::ZERO {
                true => spot,
                false => skin.at(p + RIM * inward, Some(face)),
            };
            Ok(Node {
                spot,
                inward,
                asked,
                reach: heights.sure(&asked)?,
            })
        });
        Ok(Grid {
            nodes: nodes.into_iter().collect::<Result<_, LayupError>>()?,
            tris: mesh.tris,
            rim,
            width,
        })
    }

    fn on_rim(&self, a: usize, b: usize) -> bool {
        self.rim.contains(&(a, b)) || self.rim.contains(&(b, a))
    }

    /// Where the height is asked at share `t` of the way between two points.
    /// On the rim close beside it, `beside`, or as far inside as its points.
    pub fn between(&self, skin: &Skin, [a, b]: [usize; 2], t: f64, beside: bool) -> Spot {
        let (p, q) = (&self.nodes[a], &self.nodes[b]);
        if beside && self.on_rim(a, b) {
            let at = p.spot.point.lerp(q.spot.point, t);
            let inward = p.inward.lerp(q.inward, t).normalize_or_zero();
            return skin.at(at + BESIDE * inward, Some(p.spot.face));
        }
        skin.at(p.asked.point.lerp(q.asked.point, t), Some(p.asked.face))
    }

    pub fn is_rim(&self, a: usize, b: usize) -> bool {
        self.on_rim(a, b)
    }

    pub fn highest(&self) -> f64 {
        let all = self.nodes.iter().map(|n| n.reach.height);
        all.fold(0.0, f64::max)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(t: [usize; 3], at: &[[f64; 2]]) -> f64 {
        let [a, b, c] = t.map(|n| at[n]);
        0.5 * ((b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]))
    }

    #[test]
    fn split_triangles_keep_their_area_and_way_round() {
        // Corners, then the middles of the edges 0-1, 1-2 and 2-0.
        let at = [
            [0.0, 0.0],
            [4.0, 0.0],
            [1.0, 3.0],
            [2.0, 0.0],
            [2.5, 1.5],
            [0.5, 1.5],
        ];
        for mask in 0..8usize {
            let m = [0, 1, 2].map(|k| (mask >> k & 1 == 1).then_some(3 + k));
            let mut out = Vec::new();
            split([0, 1, 2], m, &mut out);
            assert_eq!(out.len(), 1 + mask.count_ones() as usize);
            assert!(out.iter().all(|t| area(*t, &at) > 0.0), "{mask}");
            let sum: f64 = out.iter().map(|t| area(*t, &at)).sum();
            assert!((sum - 6.0).abs() < 1e-12);
        }
    }

    #[test]
    fn the_rim_is_what_one_triangle_has() {
        let rim = rim_of(&[[0, 1, 2], [0, 2, 3]]);
        let mut own: Vec<_> = rim.into_iter().collect();
        own.sort_unstable();
        assert_eq!(own, [(0, 1), (1, 2), (2, 3), (3, 0)]);
    }
}
