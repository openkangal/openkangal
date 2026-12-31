// SPDX-License-Identifier: AGPL-3.0-or-later
//! The mesh from the parts: small ones are joined to a neighbour, and pieces
//! of the boundary of one cell that face nearly the same way become one.

use super::joining::Sets;
use super::lines::Lines;
use super::links::{Far, Link, Linked, Work};
use super::polyhedron::Patch;
use crate::mesh::{Bound, Face, Mesh, Sector};
use crate::region::Walls;
use crate::Place;
use glam::DVec3;
use std::collections::BTreeMap;

/// A part with less than this share of its cell joins a neighbour: a sliver
/// has its centre too near to the wall for any use.
const SMALL: f64 = 0.3;
/// Pieces of a wall within this angle are one: its cosine.
const FLAT: f64 = 0.9;

/// What the parts and their pieces became.
#[derive(Default)]
pub(super) struct Became {
    /// The cell of each part.
    pub cell: Vec<u32>,
    /// The face of each link and the piece of the boundary of each end; those of the solid
    /// have none.
    pub face: Vec<u32>,
    pub bound: Vec<u32>,
}

/// Also what became of the parts.
pub(super) fn assemble(l: &Linked, kept: &[bool], lines: &Lines, work: &Work) -> (Mesh, Became) {
    let used = |p: u32| kept[p as usize] && (work.solid || l.parts[p as usize].fluid);
    let mut groups = join_small(l, &used);
    let bare = bare(l, &mut groups, &used);
    let used = |p: u32| used(p) && !bare[p as usize];
    let (number, fluid) = number(l, &mut groups, &used);
    let cells = number
        .iter()
        .filter(|n| **n != NONE)
        .max()
        .map_or(0, |n| n + 1);

    let mut mesh = Mesh {
        volume: vec![0.0; cells as usize],
        centre: vec![DVec3::ZERO; cells as usize],
        fluid,
        ..Mesh::default()
    };
    for (p, n) in l.parts.iter().zip(&number) {
        if *n != NONE {
            mesh.volume[*n as usize] += p.volume;
            mesh.centre[*n as usize] += p.moment;
        }
    }
    for (c, v) in mesh.centre.iter_mut().zip(&mesh.volume) {
        *c /= *v;
    }
    // Those that lead across the ends of a ring come last.
    let turned = l.links.iter().filter(|k| k.far == Far::Turn);
    let mut face = vec![NONE; l.links.len()];
    for (i, link) in l.links.iter().enumerate() {
        if link.far != Far::Turn {
            let before = mesh.faces.len();
            add_face(&mut mesh, link, &number, None);
            if mesh.faces.len() > before {
                face[i] = before as u32;
            }
        }
    }
    if let Some(bend) = &lines.bend {
        let sector = bend.sector(mesh.faces.len());
        for link in turned {
            add_face(&mut mesh, link, &number, Some(&sector));
        }
        mesh.sector = Some(sector);
    }
    let bound = bounds(&mut mesh, l, &number, work.walls);
    let became = Became {
        cell: number,
        face,
        bound,
    };
    (mesh, became)
}

fn add_face(mesh: &mut Mesh, link: &Link, number: &[u32], sector: Option<&Sector>) {
    let (a, b) = (number[link.from as usize], number[link.to as usize]);
    if a == NONE || (a == b && link.far == Far::Here) {
        return;
    }
    let at = link.patch.centre();
    let second = mesh.centre[b as usize];
    let second = match (link.far, sector) {
        (Far::Step(by), _) => second - by,
        (_, Some(s)) => s.turn * (second - s.about) + s.about,
        _ => second,
    };
    let face = Face {
        from: a,
        to: b,
        area: link.patch.area,
        start: at - mesh.centre[a as usize],
        end: at - second,
    };
    if (a as usize) < mesh.fluid {
        mesh.faces.push(face);
    } else {
        mesh.solid_faces.push(face);
    }
}

pub(super) const NONE: u32 = u32::MAX;

fn join_small(l: &Linked, used: &dyn Fn(u32) -> bool) -> Sets {
    let is_small = |p: u32| l.parts[p as usize].volume < SMALL * l.cell[p as usize];
    // For each small part the neighbour with the largest common face; a large
    // neighbour is better than another small one.
    let mut best: BTreeMap<u32, (bool, f64, u32)> = BTreeMap::new();
    for link in l.links.iter().filter(|k| k.far == Far::Here) {
        for (me, other) in [(link.from, link.to), (link.to, link.from)] {
            if is_small(me) && used(me) {
                let offer = (!is_small(other), link.patch.size(), other);
                let old = best.entry(me).or_insert(offer);
                if (offer.0, offer.1) > (old.0, old.1) {
                    *old = offer;
                }
            }
        }
    }
    let mut groups = Sets::new(l.parts.len());
    for (me, (_, _, other)) in best {
        groups.join(me, other);
    }
    while join_groups(l, used, &mut groups) {}
    groups
}

/// Joins groups that are still too small to a neighbour; false when there is none. Slivers in
/// a corner choose each other and stay a sliver together, though one more beside them touches
/// a large part. Such a cell is thousands of times smaller than those around it, and the flow
/// in it runs away.
fn join_groups(l: &Linked, used: &dyn Fn(u32) -> bool, groups: &mut Sets) -> bool {
    let of: Vec<u32> = (0..l.parts.len() as u32).map(|p| groups.of(p)).collect();
    // Of each group the volume, and the smallest cell a part of it comes from.
    let mut sizes = vec![(0.0, f64::INFINITY); of.len()];
    for (p, root) in of.iter().enumerate().filter(|p| used(p.0 as u32)) {
        let (volume, cell) = &mut sizes[*root as usize];
        *volume += l.parts[p].volume;
        *cell = cell.min(l.cell[p]);
    }
    let is_small = |root: u32| {
        let (volume, cell) = sizes[root as usize];
        volume < SMALL * cell
    };
    // By the common sides of the two.
    let mut beside: BTreeMap<(u32, u32), f64> = BTreeMap::new();
    for link in l.links.iter().filter(|k| k.far == Far::Here) {
        let (a, b) = (of[link.from as usize], of[link.to as usize]);
        if a == b || !used(link.from) || !used(link.to) {
            continue;
        }
        for (me, other) in [(a, b), (b, a)] {
            if is_small(me) {
                *beside.entry((me, other)).or_default() += link.patch.size();
            }
        }
    }
    let mut best: BTreeMap<u32, (bool, f64, u32)> = BTreeMap::new();
    for ((me, other), common) in beside {
        let offer = (!is_small(other), common, other);
        let old = best.entry(me).or_insert(offer);
        if (offer.0, offer.1) > (old.0, old.1) {
            *old = offer;
        }
    }
    let any = !best.is_empty();
    for (me, (_, _, other)) in best {
        groups.join(me, other);
    }
    any
}

/// The solid parts that nothing touches, alone or joined to each other: specks at the edge of
/// a wall whose sides are too small to count. No heat reaches them, and without a skin they
/// are no cells.
fn bare(l: &Linked, groups: &mut Sets, used: &dyn Fn(u32) -> bool) -> Vec<bool> {
    let n = l.parts.len();
    let mut skin = vec![false; n];
    for k in l.links.iter().filter(|k| used(k.from) && used(k.to)) {
        let (a, b) = (groups.of(k.from), groups.of(k.to));
        if a != b || k.far != Far::Here {
            skin[a as usize] = true;
            skin[b as usize] = true;
        }
    }
    for e in l.ends.iter().filter(|e| used(e.part)) {
        for p in [Some(e.part), e.behind].into_iter().flatten() {
            skin[groups.of(p) as usize] = true;
        }
    }
    (0..n as u32)
        .map(|p| !l.parts[p as usize].fluid && !skin[groups.of(p) as usize])
        .collect()
}

/// The cell each part belongs to, fluid first, and the number of those.
fn number(l: &Linked, groups: &mut Sets, used: &dyn Fn(u32) -> bool) -> (Vec<u32>, usize) {
    let n = l.parts.len();
    let mut out = vec![NONE; n];
    let mut next = 0;
    let mut fluid = 0;
    for wet in [true, false] {
        for i in 0..n as u32 {
            if used(i) && l.parts[i as usize].fluid == wet {
                let root = groups.of(i) as usize;
                if out[root] == NONE {
                    out[root] = next;
                    next += 1;
                }
                out[i as usize] = out[root];
            }
        }
        if wet {
            fluid = next as usize;
        }
    }
    (out, fluid)
}

/// The pieces of the boundary, those of one cell that lie on one face and
/// look the same way as one, but for those with flat cells below. Gives the piece of the fluid each end became.
fn bounds(mesh: &mut Mesh, l: &Linked, number: &[u32], walls: &dyn Walls) -> Vec<u32> {
    type Side = (u32, Place, u32);
    let mut out = vec![NONE; l.ends.len()];
    let mut pieces: BTreeMap<Side, Vec<(Patch, Vec<u32>)>> = BTreeMap::new();
    for (i, e) in l.ends.iter().enumerate() {
        let cell = number[e.part as usize];
        // Below some of them stand flat cells, which end at the wall instead.
        if cell == NONE || l.raised.get(i) == Some(&true) {
            continue;
        }
        let behind = e.behind.map_or(NONE, |b| number[b as usize]);
        let list = pieces.entry((cell, e.place, behind)).or_default();
        let unit = e.patch.area.normalize();
        match (list.iter_mut()).find(|p| p.0.area.normalize().dot(unit) > FLAT) {
            Some(p) => {
                p.0.add(&e.patch);
                p.1.push(i as u32);
            }
            None => list.push((e.patch, vec![i as u32])),
        }
    }
    for ((cell, place, behind), list) in pieces {
        for (patch, own) in list {
            let at = patch.centre();
            let bound = |cell: u32, area: DVec3, centre: DVec3| Bound {
                cell,
                place,
                area,
                offset: at - centre,
            };
            let centre = mesh.centre[cell as usize];
            if cell as usize >= mesh.fluid {
                mesh.solid_bounds.push(bound(cell, patch.area, centre));
                continue;
            }
            own.iter()
                .for_each(|i| out[*i as usize] = mesh.bounds.len() as u32);
            mesh.bounds.push(bound(cell, patch.area, centre));
            if behind != NONE {
                let other = mesh.centre[behind as usize];
                mesh.contacts
                    .push((mesh.bounds.len() as u32 - 1, mesh.solid_bounds.len() as u32));
                mesh.solid_bounds.push(bound(behind, -patch.area, other));
            }
        }
    }
    close_solid(mesh, walls);
    out
}

/// The solid also ends at rooms that were left out: what is missing of the
/// skin of a cell faces them.
fn close_solid(mesh: &mut Mesh, walls: &dyn Walls) {
    let fluid = mesh.fluid;
    let mut open = vec![DVec3::ZERO; mesh.cells() - fluid];
    for f in &mesh.solid_faces {
        open[f.from as usize - fluid] -= f.area;
        open[f.to as usize - fluid] += f.area;
    }
    for b in &mesh.solid_bounds {
        open[b.cell as usize - fluid] -= b.area;
    }
    for (i, area) in open.into_iter().enumerate() {
        let cell = fluid + i;
        if area.length() < 1e-9 * mesh.volume[cell].powf(2.0 / 3.0) {
            continue;
        }
        let near = walls.nearest(mesh.centre[cell]);
        mesh.solid_bounds.push(Bound {
            cell: cell as u32,
            place: Place::Wall(near.face),
            area,
            offset: near.point - mesh.centre[cell],
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grid::cutting::Part;

    /// A row of parts, each touching the next: these shares of their cells, and the sides
    /// between them.
    fn row(shares: &[f64], sides: &[f64]) -> Linked {
        let part = |volume: &f64| Part {
            fluid: true,
            volume: *volume,
            moment: DVec3::ZERO,
        };
        let link = |(i, side): (usize, &f64)| Link {
            from: i as u32,
            to: i as u32 + 1,
            patch: Patch::flat(DVec3::X * *side, DVec3::ZERO),
            far: Far::Here,
            cell: 0,
            side: 0,
            triangles: [true; 2],
        };
        Linked {
            parts: shares.iter().map(part).collect(),
            cell: vec![1.0; shares.len()],
            links: sides.iter().enumerate().map(link).collect(),
            ..Linked::default()
        }
    }

    fn cells(l: &Linked) -> Vec<u32> {
        let mut groups = join_small(l, &|_| true);
        number(l, &mut groups, &|_| true).0
    }

    /// Two slivers that touch each other most, and a third one between them and a large part.
    #[test]
    fn slivers_that_choose_each_other_join_a_large_part_all_the_same() {
        let l = row(&[1e-4, 1e-4, 1e-3, 1e-3, 1.0], &[0.2, 0.01, 0.1, 0.01]);
        assert_eq!(cells(&l), [0; 5]);
        // What is large enough stays by itself.
        let l = row(&[1.0, 1e-4, 1.0], &[0.1, 0.2]);
        assert_eq!(cells(&l), [0, 1, 1]);
        // Alone in a room of its own it can join nothing.
        assert_eq!(cells(&row(&[1e-4, 1e-4], &[0.1])), [0, 0]);
    }
}
