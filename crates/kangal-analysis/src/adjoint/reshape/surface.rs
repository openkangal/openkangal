// SPDX-License-Identifier: AGPL-3.0-or-later
//! The corners of the mesh on the faces that move: where each may go, how far
//! before a wall gets thin, and the mean over its neighbours that keeps the
//! surface smooth.

use super::super::refuse;
use super::Reshape;
use crate::AnalysisError;
use glam::DVec3;
use kangal_fe::adjoint::{left_free, Corner, FaceSides};
use kangal_field::{Mesh, TET_FACES};
use std::collections::BTreeMap;

/// A corner that would have to go farther than this to move its face by 1
/// stays: the faces meet at too flat an angle.
const LONGEST: f64 = 3.0;
/// Normals of one flat face differ by less than this (cosine).
const FLAT: f64 = 0.999_999;
/// A wall is looked for from this part of the side of an element on.
const BESIDE: f64 = 1e-3;

/// A neighbour and how much it counts.
type Weights = Vec<(u32, f64)>;

pub(super) struct Surface {
    /// Those that may move, as they were.
    pub(super) corners: Vec<Corner>,
    /// The directions every node of the mesh may go along by itself.
    pub(super) free: Vec<Vec<[f64; 3]>>,
    /// The side of an element on the faces, mm.
    pub(super) side: f64,
    share: Vec<f64>,
    /// The way in and out of each corner, mm; the first is 0 or below.
    room: Vec<[f64; 2]>,
    weights: Vec<Weights>,
    of_node: BTreeMap<u32, Vec<usize>>,
}

struct Triangle {
    face: u32,
    at: [DVec3; 3],
}

impl Triangle {
    /// Where the ray from `p` along `way` goes through it.
    fn hit(&self, p: DVec3, way: DVec3) -> Option<f64> {
        let [a, b, c] = self.at;
        let (u, v) = (b - a, c - a);
        let h = way.cross(v);
        let det = u.dot(h);
        if det.abs() < 1e-14 * u.length() * v.length() {
            return None;
        }
        let from = p - a;
        let s = from.dot(h) / det;
        let q = from.cross(u);
        let t = way.dot(q) / det;
        let inside = s >= -1e-9 && t >= -1e-9 && s + t <= 1.0 + 1e-9;
        inside.then(|| v.dot(q) / det).filter(|far| *far > 0.0)
    }
}

fn triangles(mesh: &Mesh, sides: &FaceSides) -> Vec<Triangle> {
    let block = &mesh.blocks[0];
    let each = sides.iter().flat_map(|(face, own)| {
        own.iter().map(move |&(e, f)| {
            let conn = block.element(e as usize);
            let at = TET_FACES[f as usize].map(|k| DVec3::from(mesh.nodes[conn[k] as usize]));
            Triangle { face: *face, at }
        })
    });
    each.collect()
}

/// Which faces are flat.
fn flat(all: &[Triangle]) -> BTreeMap<u32, bool> {
    let mut first: BTreeMap<u32, DVec3> = BTreeMap::new();
    let mut out = BTreeMap::new();
    for t in all {
        let normal = (t.at[1] - t.at[0])
            .cross(t.at[2] - t.at[0])
            .normalize_or_zero();
        let own = *first.entry(t.face).or_insert(normal);
        let is = out.entry(t.face).or_insert(true);
        *is &= own.dot(normal) > FLAT;
    }
    out
}

impl Surface {
    pub(super) fn new(
        mesh: &Mesh,
        sides: &FaceSides,
        corners: Vec<Corner>,
        asked: &Reshape,
    ) -> Result<Surface, AnalysisError> {
        let moves = |f: &u32| asked.faces.contains(f);
        let at = |c: &Corner| DVec3::from(mesh.nodes[c.node as usize]);
        let all = triangles(mesh, sides);
        let flat = flat(&all);
        let mut meetings: BTreeMap<u32, Vec<&Corner>> = BTreeMap::new();
        for c in &corners {
            meetings.entry(c.node).or_default().push(c);
        }
        let can = |c: &&Corner| c.faces.iter().all(moves) && DVec3::from(c.way).length() < LONGEST;
        let own: Vec<Corner> = corners.iter().filter(can).cloned().collect();
        let share: Vec<f64> = (own.iter())
            .map(|c| (asked.share)(at(c)).clamp(0.0, 1.0))
            .collect();
        if share.iter().all(|s| *s == 0.0) {
            return Err(refuse(
                "no corner of the faces that may move can go anywhere",
            ));
        }
        let mut free = vec![left_free(&[]); mesh.nodes.len()];
        for (n, all) in &meetings {
            let slides = |c: &&Corner| match c.faces[..] {
                [f] => !moves(&f) && flat[&f],
                _ => false,
            };
            // A curved face would be left by a corner that slides along it.
            free[*n as usize] = match all.iter().all(slides) {
                true => left_free(&all.iter().map(|c| c.normal).collect::<Vec<_>>()),
                false => Vec::new(),
            };
        }
        let on = |t: &&Triangle| moves(&t.face);
        let areas: Vec<f64> = (all.iter().filter(on))
            .map(|t| 0.5 * (t.at[1] - t.at[0]).cross(t.at[2] - t.at[0]).length())
            .collect();
        // The side of an even triangle of the mean area.
        let side = (areas.iter().sum::<f64>() / areas.len() as f64 * 2.31).sqrt();
        let mut out = Surface {
            weights: weights(&own, &at, asked.radius.max(1.01 * side)),
            room: Vec::new(),
            of_node: BTreeMap::new(),
            free,
            side,
            share,
            corners: own,
        };
        out.room = out.rooms(&all, &at, &meetings, asked);
        for (i, c) in out.corners.iter().enumerate() {
            out.of_node.entry(c.node).or_default().push(i);
        }
        Ok(out)
    }

    /// How far each corner may go before a wall or a gap is too thin.
    fn rooms(
        &self,
        all: &[Triangle],
        at: &dyn Fn(&Corner) -> DVec3,
        meetings: &BTreeMap<u32, Vec<&Corner>>,
        asked: &Reshape,
    ) -> Vec<[f64; 2]> {
        let least = BESIDE * self.side;
        let seen = |c: &Corner, sign: f64| {
            let way = sign * DVec3::from(c.normal);
            let from = at(c) + least * way;
            let hits = all.iter().filter_map(|t| Some((t.hit(from, way)?, t.face)));
            let near = hits.reduce(|a, b| if b.0 < a.0 { b } else { a });
            let Some((far, face)) = near else {
                return f64::INFINITY;
            };
            let room = (far + least - asked.wall).max(0.0);
            // Where both sides move each has half of it.
            if asked.faces.contains(&face) {
                0.5 * room
            } else {
                room
            }
        };
        // On a rim the ray would run along the face beside.
        let is_inside = |c: &Corner| meetings[&c.node].len() == 1;
        let own: Vec<Option<[f64; 2]>> = (self.corners.iter())
            .map(|c| is_inside(c).then(|| [seen(c, -1.0), seen(c, 1.0)]))
            .collect();
        let nearest = |c: &Corner| {
            let inside = self.corners.iter().zip(&own);
            let known =
                inside.filter_map(|(o, room)| Some((at(o).distance_squared(at(c)), (*room)?)));
            let near = known.reduce(|a, b| if b.0 < a.0 { b } else { a });
            near.map_or([f64::INFINITY; 2], |n| n.1)
        };
        let each = self.corners.iter().zip(&own).zip(&self.share);
        each.map(|((c, own), share)| {
            let [inwards, outwards] = own.unwrap_or_else(|| nearest(c));
            [
                -share * asked.reach[0].min(inwards),
                share * asked.reach[1].min(outwards),
            ]
        })
        .collect()
    }

    /// Ways within the room there is.
    pub(super) fn held(&self, way: impl Iterator<Item = f64>) -> Vec<f64> {
        let both = way.zip(&self.room);
        both.map(|(w, [low, high])| w.clamp(*low, *high)).collect()
    }

    /// `by` without what goes on past the end of a way.
    pub(super) fn open(&self, way: &[f64], by: &[f64]) -> Vec<f64> {
        let near = 1e-9 * self.side;
        let each = way.iter().zip(&self.room).zip(by);
        each.map(|((w, [low, high]), by)| {
            let ends = (*by < 0.0 && *w <= low + near) || (*by > 0.0 && *w >= high - near);
            if ends {
                0.0
            } else {
                *by
            }
        })
        .collect()
    }

    /// The smooth way along the changes `by`: what is steepest when every
    /// corner goes by a mean of its neighbours.
    pub(super) fn smooth(&self, by: &[f64]) -> Vec<f64> {
        self.ways(&self.spread(by))
    }

    /// The changes with what the ways are the means of, each times the root of
    /// its area: in these numbers every bit of the surface counts alike.
    pub(super) fn spread(&self, by: &[f64]) -> Vec<f64> {
        let mut spread = vec![0.0; by.len()];
        for ((own, by), share) in self.weights.iter().zip(by).zip(&self.share) {
            for (k, w) in own {
                spread[*k as usize] += w * by * share;
            }
        }
        for (s, c) in spread.iter_mut().zip(&self.corners) {
            *s /= c.area.max(f64::MIN_POSITIVE).sqrt();
        }
        spread
    }

    /// The way of each corner for such numbers.
    pub(super) fn ways(&self, spread: &[f64]) -> Vec<f64> {
        let even = |k: u32| {
            let area = self.corners[k as usize].area;
            spread[k as usize] / area.max(f64::MIN_POSITIVE).sqrt()
        };
        let mean = |own: &Weights| own.iter().map(|(k, w)| w * even(*k)).sum::<f64>();
        let each = self.weights.iter().zip(&self.share);
        each.map(|(own, share)| share * mean(own)).collect()
    }

    /// The movement of the nodes for the ways of the corners.
    pub(super) fn given(&self, count: usize, way: &[f64]) -> Vec<[f64; 3]> {
        let mut out = vec![[0.0; 3]; count];
        for (c, way) in self.corners.iter().zip(way) {
            let to = &mut out[c.node as usize];
            (0..3).for_each(|k| to[k] += way * c.way[k]);
        }
        out
    }

    /// How the result and the volume change with the way of each corner, from
    /// what the corners of the mesh say as it is now.
    pub(super) fn by_way(&self, now: &[Corner]) -> [Vec<f64>; 2] {
        let mut out = [0, 1].map(|_| vec![0.0; self.corners.len()]);
        for c in now {
            for i in self.of_node.get(&c.node).into_iter().flatten() {
                let along = DVec3::from(c.normal).dot(self.corners[*i].way.into());
                out[0][*i] += c.change * along;
                out[1][*i] += c.area * along;
            }
        }
        out
    }

    /// The faces that may move as they were, with the way of each corner.
    pub(super) fn skin(
        &self,
        mesh: &Mesh,
        sides: &FaceSides,
        way: &[f64],
    ) -> Vec<([DVec3; 3], [f64; 3])> {
        let block = &mesh.blocks[0];
        let mut out = Vec::new();
        for (face, own) in sides {
            for &(e, f) in own {
                let conn = block.element(e as usize);
                let nodes = TET_FACES[f as usize].map(|k| conn[k]);
                let of = |n: u32| {
                    let mut all = self.of_node.get(&n).into_iter().flatten();
                    let own = all.find(|i| self.corners[**i].faces.contains(face));
                    own.map(|i| way[*i])
                };
                let ways = nodes.map(of);
                if ways.iter().any(Option::is_some) {
                    let at = nodes.map(|n| DVec3::from(mesh.nodes[n as usize]));
                    out.push((at, ways.map(|w| w.unwrap_or(0.0))));
                }
            }
        }
        out
    }
}

/// The neighbours of each corner within `radius` that look the same way: a
/// smooth hump, times what each stands for, 1 in all.
fn weights(corners: &[Corner], at: &dyn Fn(&Corner) -> DVec3, radius: f64) -> Vec<Weights> {
    let cell = |p: DVec3| (p / radius).floor().to_array().map(|v| v as i64);
    let mut cells: BTreeMap<[i64; 3], Vec<u32>> = BTreeMap::new();
    for (i, c) in (0u32..).zip(corners) {
        cells.entry(cell(at(c))).or_default().push(i);
    }
    let one = |c: &Corner| -> Weights {
        let (p, [x, y, z]) = (at(c), cell(at(c)));
        let mut own = Weights::new();
        for n in 0..27 {
            let beside = [x + n % 3 - 1, y + n / 3 % 3 - 1, z + n / 9 - 1];
            for &k in cells.get(&beside).into_iter().flatten() {
                let other = &corners[k as usize];
                let off = at(other).distance_squared(p) / (radius * radius);
                let along = DVec3::from(other.normal).dot(c.normal.into()).max(0.0);
                if off < 1.0 && along > 0.0 {
                    own.push((k, (1.0 - off).powi(2) * along * other.area));
                }
            }
        }
        let whole: f64 = own.iter().map(|w| w.1).sum();
        own.iter_mut()
            .for_each(|w| w.1 /= whole.max(f64::MIN_POSITIVE));
        own
    };
    corners.iter().map(one).collect()
}
