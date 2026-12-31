// SPDX-License-Identifier: AGPL-3.0-or-later
//! The sharp edges of the part, which the lattice cuts off, put back: the
//! corners of the mesh nearest to them are moved onto them, as long as no
//! element there gets too flat. What cannot be moved is counted.
//!
//! Design: `docs/design/mesh-in-any-case.md`.

use super::cut::{Side, Tets};
use super::places::Places;
use super::skin::{Crease, Skin};
use crate::predicates::volume6;
use crate::shape::{level, shape};
use crate::{HashMap, MeshError, MeshOptions, NodeOn};
use glam::DVec3;
use kangal_field::TET_EDGES;

/// How far a corner may be moved, in steps of the lattice.
const REACH: f64 = 0.75;
/// Each round finds what the one before made room for.
const ROUNDS: usize = 3;
/// Corners tried for a corner of the part.
const TRIED: usize = 4;
/// An element beside a moved corner keeps a volume against its edges of at
/// least this part of an even one's,
const FULL: f64 = 0.1;
/// and all angles between its sides this far from 0 and 180 degrees.
const LEAST_ANGLE: f64 = 9.0;

/// Where the corners of a mesh lie, and on which face of the part its sides.
pub(super) struct Fit {
    /// Those on edges and corners of the part.
    pub on: HashMap<u32, NodeOn>,
    /// The face of each side.
    pub faces: Vec<u32>,
    /// The corners of the mesh that should lie on a sharp edge and do not.
    pub beside: usize,
}

struct Fitting<'a> {
    mesh: &'a mut Tets,
    skin: &'a Skin,
    sides: &'a [Side],
    stars: Vec<Vec<u32>>,
    /// The corners on the skin, in order.
    outer: Vec<u32>,
    on: HashMap<u32, NodeOn>,
    /// The sharp edges between two faces, the smaller first.
    between: HashMap<(u32, u32), Vec<usize>>,
    /// Which corners of the part are done.
    done: Vec<bool>,
    reach: f64,
    least: f64,
}

/// Moves corners of `mesh`, made with steps of `h`, onto the sharp edges.
pub(super) fn fit(
    mesh: &mut Tets,
    skin: &Skin,
    sides: &[Side],
    h: f64,
    opts: &MeshOptions,
) -> Result<Fit, MeshError> {
    let mut outer: Vec<u32> = sides.iter().flat_map(|s| s.nodes).collect();
    outer.sort_unstable();
    outer.dedup();
    let mut between: HashMap<(u32, u32), Vec<usize>> = HashMap::default();
    for (i, c) in skin.creases.iter().enumerate() {
        let [a, b] = c.faces.map(|f| f as u32);
        between.entry((a.min(b), a.max(b))).or_default().push(i);
    }
    let mut own = Fitting {
        stars: mesh.stars(),
        mesh,
        skin,
        sides,
        outer,
        on: HashMap::default(),
        between,
        done: vec![false; skin.corners.len()],
        reach: REACH * h,
        least: level(LEAST_ANGLE),
    };
    let mut beside = 0;
    for _ in 0..ROUNDS {
        if skin.creases.is_empty() {
            break;
        }
        opts.check_stop()?;
        own.corners();
        beside = own.edges();
        if beside == 0 {
            break;
        }
        own.even_out();
    }
    opts.check_stop()?;
    let faces = own.faces();
    Ok(Fit {
        on: own.on,
        faces,
        beside,
    })
}

impl Fitting<'_> {
    fn at(&self, v: u32) -> DVec3 {
        self.mesh.points[v as usize]
    }

    fn element(&self, e: u32) -> [DVec3; 4] {
        self.mesh.tets[e as usize].map(|v| self.at(v))
    }

    /// The worst shape of the elements at `v`.
    fn worst(&self, v: u32) -> f64 {
        let own = self.stars[v as usize].iter();
        own.map(|e| shape(self.element(*e))).fold(1.0, f64::min)
    }

    /// Moves `v` if the elements at it stay good enough.
    fn moved(&mut self, v: u32, to: DVec3) -> bool {
        let from = std::mem::replace(&mut self.mesh.points[v as usize], to);
        let good = self.stars[v as usize].iter().all(|e| {
            let p = self.element(*e);
            shape(p) >= self.least && fullness(p) >= FULL
        });
        if !good {
            self.mesh.points[v as usize] = from;
        }
        good
    }

    /// The faces of the part the sides stand for.
    fn faces(&self) -> Vec<u32> {
        const PIECE: usize = 512;
        let pieces = kangal_geom::parallel::map(self.sides.len().div_ceil(PIECE), |n| {
            let own = &self.sides[n * PIECE..((n + 1) * PIECE).min(self.sides.len())];
            let face = |s: &Side| self.skin.face_of(&s.nodes.map(|v| self.at(v)));
            own.iter().map(face).collect::<Vec<_>>()
        });
        pieces.into_iter().flatten().collect()
    }

    fn corners(&mut self) {
        let outer = self.outer.iter().map(|&v| (v, self.at(v)));
        let places = Places::new(self.reach, outer);
        for (i, &(corner, to)) in self.skin.corners.iter().enumerate() {
            if self.done[i] {
                continue;
            }
            let near = places.around(to).filter(|(v, p)| {
                let taken = matches!(self.on.get(v), Some(NodeOn::Vertex(_)));
                !taken && p.distance(to) < self.reach
            });
            let mut near: Vec<(f64, u32)> = near.map(|(v, p)| (p.distance(to), *v)).collect();
            near.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            for (_, v) in near.into_iter().take(TRIED) {
                if self.moved(v, to) {
                    self.on.insert(v, NodeOn::Vertex(corner));
                    self.done[i] = true;
                    break;
                }
            }
        }
    }

    /// Moves the corners between sides of two faces onto the edge between them;
    /// how many could not be.
    fn edges(&mut self) -> usize {
        let faces = self.faces();
        let mut at: Vec<(u32, u32)> = Vec::with_capacity(3 * faces.len());
        for (s, f) in self.sides.iter().zip(faces) {
            at.extend(s.nodes.map(|v| (v, f)));
        }
        at.sort_unstable();
        at.dedup();
        let mut beside = 0;
        for own in at.chunk_by(|a, b| a.0 == b.0) {
            let v = own[0].0;
            if own.len() < 2 || self.on.contains_key(&v) {
                continue;
            }
            let here = self.at(v);
            let mut best: Option<(f64, DVec3, usize)> = None;
            for (i, a) in own.iter().enumerate() {
                for b in &own[i + 1..] {
                    for &c in self.between.get(&(a.1, b.1)).into_iter().flatten() {
                        let crease = &self.skin.creases[c];
                        let to = nearest_on(crease, here);
                        let d = to.distance(here);
                        if best.is_none_or(|b| d < b.0) {
                            best = Some((d, to, crease.edge));
                        }
                    }
                }
            }
            let Some((d, to, edge)) = best else { continue };
            if d < self.reach && self.moved(v, to) {
                self.on.insert(v, NodeOn::Edge(edge));
            } else {
                beside += 1;
            }
        }
        beside
    }

    /// Moves the corners inside to the middle of their neighbours where that is
    /// better for the worst element.
    fn even_out(&mut self) {
        let mut outer = vec![false; self.mesh.points.len()];
        self.outer.iter().for_each(|v| outer[*v as usize] = true);
        for v in (0..outer.len() as u32).filter(|v| !outer[*v as usize]) {
            let own = self.stars[v as usize].iter();
            let mut near: Vec<u32> = own.flat_map(|e| self.mesh.tets[*e as usize]).collect();
            near.sort_unstable();
            near.dedup();
            near.retain(|n| *n != v);
            if near.is_empty() {
                continue;
            }
            let sum: DVec3 = near.iter().map(|n| self.at(*n)).sum();
            let before = self.worst(v);
            let to = sum / near.len() as f64;
            let from = std::mem::replace(&mut self.mesh.points[v as usize], to);
            if self.worst(v) <= before {
                self.mesh.points[v as usize] = from;
            }
        }
    }
}

/// The nearest place on the line of `c`.
fn nearest_on(c: &Crease, p: DVec3) -> DVec3 {
    let on = c.line.windows(2).map(|w| {
        let along = w[1] - w[0];
        let long = along.length_squared();
        let t = if long > 0.0 {
            ((p - w[0]).dot(along) / long).clamp(0.0, 1.0)
        } else {
            0.0
        };
        w[0] + along * t
    });
    let away = |q: &DVec3| q.distance_squared(p);
    let best = on.min_by(|a, b| away(a).total_cmp(&away(b)));
    best.unwrap_or(p)
}

/// The volume against the lengths of the edges, 1 for an even element.
pub(super) fn fullness(p: [DVec3; 4]) -> f64 {
    let half = volume6(p[0], p[1], p[2], p[3]) / 2.0;
    let edges: f64 = TET_EDGES
        .iter()
        .map(|&(a, b)| p[a].distance_squared(p[b]))
        .sum();
    12.0 * half.max(0.0).cbrt().powi(2) / edges
}
