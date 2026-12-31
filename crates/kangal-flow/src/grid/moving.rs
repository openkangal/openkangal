// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a wall does to the cells when it moves a little.
//!
//! A cell knows a wall only by the distances at its corners. So a change of the shape of
//! the cells is brought back to those distances, corner by corner, by cutting the cell
//! again with a distance a hundred thousandth of a cell larger and smaller; and a distance
//! is one with the way the wall has moved at its nearest point. Which small parts join
//! which cell stays as it is. Where a thin wall runs between corners the cells know the places
//! it is met at (`sheets.rs`), and those are moved in the same way.

use super::assemble::{Became, NONE};
use super::closing::Closing;
use super::cutting::{cut, Cut, Seen};
use super::distances::{Distances, Spot};
use super::halving::{Halved, Key};
use super::links::Linked;
use super::polyhedron::Patch;
use super::rims::Rims;
use super::sheets::{Between, Edge, Sheets};
use crate::region::{Opening, Walls};
use crate::{Mesh, Place};
use glam::DVec3;
use std::collections::{BTreeMap, HashMap};

/// The cells with where each of their pieces came from.
pub(crate) struct Followed {
    pub(super) halved: Halved,
    pub(super) linked: Linked,
    pub(super) became: Became,
}

/// How a number changes with the volumes of a mesh; with area, start and end of the faces
/// between its cells; with area and offset of the pieces of its boundary.
pub(crate) struct ByMesh<'a> {
    pub volume: &'a [f64],
    pub faces: &'a [[DVec3; 3]],
    pub bounds: &'a [[DVec3; 2]],
    /// With the places of the cells and of the pieces of the boundary by themselves; empty:
    /// only the ways between them count.
    pub centre: &'a [DVec3],
    pub places: &'a [DVec3],
}

/// A corner whose distance was asked of the walls.
struct Root {
    /// How the number changes with that distance.
    by: f64,
    /// Where the wall is nearest.
    point: DVec3,
    /// The side of a thin wall it belongs to.
    face: Option<u32>,
    /// The nearest piece of a wall among the cells round it, and how far away.
    piece: Option<(u32, f64)>,
}

/// A piece of the skin as it stands in the mesh, with other pieces.
#[derive(Clone, Copy)]
struct Whole {
    /// How the number changes with its area.
    area: DVec3,
    /// How the number changes with its centre.
    by_at: DVec3,
    centre: DVec3,
    sizes: f64,
}

impl Whole {
    /// What a part of it counts, up to a constant.
    fn counts(&self, p: &Patch) -> f64 {
        self.area.dot(p.area) + self.by_at.dot(p.centre() - self.centre) * p.sizes() / self.sizes
    }
}

impl Followed {
    /// How a number changes when each piece of a wall moves into the fluid, per metre;
    /// zero for the other pieces of the boundary.
    pub fn by_walls(
        &self,
        walls: &dyn Walls,
        openings: &[Opening],
        mesh: &Mesh,
        by: &ByMesh,
        stopped: &dyn Fn() -> bool,
    ) -> Option<Vec<f64>> {
        let walls = &Rims::new(walls, openings);
        let (closing, fine) = Closing::of(openings, walls, &self.halved);
        let mut distances = Distances::new(&self.halved, walls, &closing, fine);
        let sums = Sums::new(self, mesh, by);
        let mut roots: BTreeMap<Key, Root> = BTreeMap::new();
        let mut met: BTreeMap<(Edge, usize), Root> = BTreeMap::new();
        for (i, k) in self.halved.cells.iter().enumerate() {
            if i % 4096 == 0 && stopped() {
                return None;
            }
            if self.linked.uncut[i] {
                continue;
            }
            let corners = distances.corners(*k);
            let own = self.linked.sheets.of(&self.halved, *k);
            let whole = own.is_empty() && corners.iter().all(|c| c.distance > 0.0);
            if whole || !sums.is_used(i) {
                continue;
            }
            let (middle, size) = self.halved.extent(*k);
            let wet = walls.nearest(middle).distance > 0.0;
            let step = 1e-5 * size.min_element();
            let seen = Seen::of(k.at);
            let counts = |c: &[Spot; 8]| sums.counts(i, &cut(c, &own, size, wet, seen));
            for (n, b) in own.iter().enumerate() {
                for end in 0..2 {
                    let line = Line::new(&corners, b, end);
                    let moved = |by: f64| {
                        let mut own = own.clone();
                        own[n].crossing.at[end] += by / line.long;
                        sums.counts(i, &cut(&corners, &own, size, wet, seen))
                    };
                    // The wall that grows comes towards the corner at this end.
                    let away = if end == 0 { 1.0 } else { -1.0 };
                    let slope = away * (moved(step) - moved(-step)) / (2.0 * step);
                    if slope == 0.0 {
                        continue;
                    }
                    let name = (Sheets::name(&self.halved, *k, b), end);
                    let root = met.entry(name).or_insert_with(|| Root {
                        by: 0.0,
                        point: line.met,
                        face: Some(b.crossing.faces[end]),
                        piece: None,
                    });
                    root.by += slope / line.slant(walls);
                    sums.look(i, root);
                }
            }
            for corner in 0..8 {
                let moved = |by: f64| {
                    let mut c = corners;
                    c[corner].distance += by;
                    counts(&c)
                };
                // On the wall itself the cells grow into others on one side: the other tells
                // the same.
                let slope = if corners[corner].distance.abs() > 2.0 * step {
                    (moved(step) - moved(-step)) / (2.0 * step)
                } else {
                    (moved(0.0) - moved(-step)) / step
                };
                if slope == 0.0 {
                    continue;
                }
                for (key, part) in distances.roots(*k, corner) {
                    let root = roots.entry(key).or_insert_with(|| Root {
                        by: 0.0,
                        point: walls.nearest(distances.asked(key)).point,
                        face: None,
                        piece: None,
                    });
                    root.by += part * slope;
                    sums.look(i, root);
                }
            }
        }
        let mut out = vec![0.0; mesh.bounds.len()];
        for r in roots.values().chain(met.values()) {
            // Material that grows brings the wall nearer.
            if let Some((b, _)) = r.piece {
                out[b as usize] -= r.by;
            }
        }
        Some(out)
    }
}

/// The way from a corner to the thin wall between it and another one.
struct Line {
    long: f64,
    met: DVec3,
    /// Towards the wall, a thousandth of the way between the corners.
    step: DVec3,
}

impl Line {
    fn new(corners: &[Spot; 8], b: &Between, end: usize) -> Line {
        let [from, to] = b.ends.map(|c| corners[c].at);
        let way = to - from;
        Line {
            long: way.length(),
            met: from + way * b.crossing.at[end],
            step: way * if end == 0 { 1e-3 } else { -1e-3 },
        }
    }

    /// How far the wall lies below a point one metre before it on this way.
    fn slant(&self, walls: &dyn Walls) -> f64 {
        let before = walls.nearest(self.met - self.step).distance;
        (before / self.step.length()).clamp(0.05, 1.0)
    }
}

/// The mesh, seen from the parts of each cut cell.
struct Sums<'a> {
    of: &'a Followed,
    mesh: &'a Mesh,
    /// By cell of the mesh: with the volume of a part, and with volume times centre.
    volume: Vec<f64>,
    moment: Vec<DVec3>,
    /// By face and by piece of the boundary.
    faces: Vec<Whole>,
    bounds: Vec<Whole>,
    /// The links cut from a side, and the ends of the parts of a cell.
    links: HashMap<(u32, u8), Vec<u32>>,
    ends: HashMap<u32, Vec<u32>>,
}

impl<'a> Sums<'a> {
    fn new(of: &'a Followed, mesh: &'a Mesh, by: &ByMesh) -> Sums<'a> {
        let (l, became) = (&of.linked, &of.became);
        let mut centre = vec![DVec3::ZERO; mesh.fluid];
        for (f, d) in mesh.faces.iter().zip(by.faces) {
            centre[f.from as usize] -= d[1];
            centre[f.to as usize] -= d[2];
        }
        for (b, d) in mesh.bounds.iter().zip(by.bounds) {
            centre[b.cell as usize] -= d[1];
        }
        for (own, by) in centre.iter_mut().zip(by.centre) {
            *own += *by;
        }
        let none = Whole {
            area: DVec3::ZERO,
            by_at: DVec3::ZERO,
            centre: DVec3::ZERO,
            sizes: 1.0,
        };
        let mut faces = vec![none; mesh.faces.len()];
        let mut links: HashMap<(u32, u8), Vec<u32>> = HashMap::new();
        for (i, (k, f)) in l.links.iter().zip(&became.face).enumerate() {
            if *f == NONE {
                continue;
            }
            let d = by.faces[*f as usize];
            faces[*f as usize] = Whole {
                area: d[0],
                by_at: d[1] + d[2],
                centre: k.patch.centre(),
                sizes: k.patch.sizes(),
                ..none
            };
            links.entry((k.cell, k.side)).or_default().push(i as u32);
        }
        let mut cell_of = vec![0u32; l.parts.len()];
        for (c, first) in l.first.iter().enumerate() {
            let next = l.first.get(c + 1).map_or(l.parts.len(), |n| *n as usize);
            cell_of[*first as usize..next].fill(c as u32);
        }
        let mut bounds: Vec<Whole> = (mesh.bounds.iter().zip(by.bounds))
            .map(|(b, d)| Whole {
                area: d[0],
                by_at: d[1],
                centre: mesh.bound_centre(b),
                sizes: 0.0,
                ..none
            })
            .collect();
        for (own, by) in bounds.iter_mut().zip(by.places) {
            own.by_at += *by;
        }
        let mut ends: HashMap<u32, Vec<u32>> = HashMap::new();
        for (i, (e, b)) in l.ends.iter().zip(&became.bound).enumerate() {
            if *b != NONE {
                bounds[*b as usize].sizes += e.patch.sizes();
                (ends.entry(cell_of[e.part as usize]).or_default()).push(i as u32);
            }
        }
        Sums {
            volume: (0..mesh.fluid)
                .map(|i| by.volume[i] - centre[i].dot(mesh.centre[i]) / mesh.volume[i])
                .collect(),
            moment: (0..mesh.fluid)
                .map(|i| centre[i] / mesh.volume[i])
                .collect(),
            of,
            mesh,
            faces,
            bounds,
            links,
            ends,
        }
    }

    fn parts(&self, cell: usize) -> std::ops::Range<usize> {
        let first = &self.of.linked.first;
        let end = first
            .get(cell + 1)
            .map_or(self.of.linked.parts.len(), |n| *n as usize);
        first[cell] as usize..end
    }

    /// Whether some fluid of the cell is in the mesh.
    fn is_used(&self, cell: usize) -> bool {
        self.parts(cell).any(|p| self.number(p).is_some())
    }

    fn number(&self, part: usize) -> Option<usize> {
        let n = self.of.became.cell[part];
        (n != NONE && (n as usize) < self.mesh.fluid).then_some(n as usize)
    }

    /// What the parts of a cell count when it is cut like this, up to a constant.
    fn counts(&self, cell: usize, c: &Cut) -> f64 {
        let l = &self.of.linked;
        let mut out = 0.0;
        // The part each was before: a wall that comes or goes changes their numbers.
        let was: Vec<Option<usize>> = (c.parts.iter())
            .map(|p| {
                let at = (p.fluid && p.volume > 0.0).then(|| p.moment / p.volume)?;
                (self.parts(cell))
                    .filter(|i| l.parts[*i].fluid)
                    .map(|i| (i, (l.parts[i].moment / l.parts[i].volume).distance(at)))
                    .min_by(|a, b| a.1.total_cmp(&b.1))
                    .map(|(i, _)| i)
            })
            .collect();
        for (p, was) in c.parts.iter().zip(&was) {
            if let Some(n) = was.and_then(|i| self.number(i)) {
                out += self.volume[n] * p.volume + self.moment[n].dot(p.moment);
            }
        }
        let none = Vec::new();
        let ends = self.ends.get(&(cell as u32)).unwrap_or(&none);
        for side in 0..6 {
            let links = self.links.get(&(cell as u32, side as u8)).unwrap_or(&none);
            for t in 0..2 {
                for (part, patch) in c.open(side, t) {
                    // Of several pieces that of the same part.
                    let part = was[usize::from(part)].map(|p| p as u32);
                    let own = |a: u32, b: u32| !c.thin || [a, b].map(Some).contains(&part);
                    for k in links {
                        let link = &l.links[*k as usize];
                        if link.triangles[t] && own(link.from, link.to) {
                            let f = self.of.became.face[*k as usize];
                            out += self.faces[f as usize].counts(&patch);
                        }
                    }
                    let closes = Some((side as u8, t as u8));
                    let end = (ends.iter()).find(|e| {
                        let e = &l.ends[**e as usize];
                        e.closes == closes && own(e.part, e.part)
                    });
                    if let Some(e) = end {
                        let b = self.of.became.bound[*e as usize];
                        out += self.bounds[b as usize].counts(&patch);
                    }
                }
            }
        }
        let walls = c.walls.iter().map(|w| (true, &w.patch));
        for (wall, patch) in walls.chain(c.openings.iter().map(|o| (false, &o.1))) {
            if let Some(b) = self.like(ends, patch, wall) {
                out += self.bounds[b].counts(patch);
            }
        }
        out
    }

    /// The piece of the boundary among `ends` that a new piece belongs to: it looks the same
    /// way.
    fn like(&self, ends: &[u32], patch: &Patch, wall: bool) -> Option<usize> {
        let l = &self.of.linked;
        let unit = patch.area.normalize_or_zero();
        ends.iter()
            .map(|e| (*e, &l.ends[*e as usize]))
            .filter(|(_, e)| matches!(e.place, Place::Wall(_)) == wall)
            .map(|(i, e)| {
                let near = e.patch.centre().distance_squared(patch.centre());
                let along = e.patch.area.normalize_or_zero().dot(unit);
                (i, (along * 1e6).round(), near)
            })
            .max_by(|a, b| a.1.total_cmp(&b.1).then(b.2.total_cmp(&a.2)))
            .map(|(i, ..)| self.of.became.bound[i as usize] as usize)
    }

    /// Looks for the piece of a wall nearest to a corner's point in a cell of the mesh.
    fn look(&self, cell: usize, root: &mut Root) {
        for e in self.ends.get(&(cell as u32)).into_iter().flatten() {
            let b = self.of.became.bound[*e as usize];
            let piece = &self.mesh.bounds[b as usize];
            let Place::Wall(face) = piece.place else {
                continue;
            };
            if root.face.is_some_and(|f| f != face) {
                continue;
            }
            let away = self.mesh.bound_centre(piece).distance(root.point);
            if root.piece.is_none_or(|p| away < p.1) {
                root.piece = Some((b, away));
            }
        }
    }
}
