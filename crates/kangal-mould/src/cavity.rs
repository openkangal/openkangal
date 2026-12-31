// SPDX-License-Identifier: AGPL-3.0-or-later
//! The part as the room that is filled: tetrahedra with the wall each lies
//! in, and the volume that belongs to each node (docs/design/moulding.md,
//! "The walls").

use crate::thickness::Wall;
use crate::MouldError;
use glam::DVec3;
use kangal_field::{ElementSearch, Mesh};
use kangal_linsolve::Csr;

/// One tetrahedron.
#[derive(Clone, Debug)]
pub(crate) struct Piece {
    pub nodes: [u32; 4],
    pub volume: f64,
    /// The slope of each corner's share.
    pub slopes: [DVec3; 4],
    /// Where its entries stand in the matrix, row after row.
    pub places: [[u32; 4]; 4],
}

/// A round channel lets as much melt through, and cools about as fast, as a
/// gap of this part of its diameter: 0.61 for a thick liquid, 0.56 for an
/// exponent of 0.3, 0.65 for the cooling (docs/design/moulding.md, "Runners").
const ROUND: f64 = 0.6;
/// Bodies this near to each other touch, by the thickness of the wall.
const TOUCH: f64 = 0.02;

/// One body of a cavity.
pub struct Room<'a> {
    pub mesh: &'a Mesh,
    /// A round channel and not a wall.
    pub round: bool,
}

/// The cavity a part is moulded in.
pub struct Cavity {
    pub(crate) at: Vec<DVec3>,
    pub(crate) pieces: Vec<Piece>,
    pub(crate) walls: Vec<Wall>,
    /// The volume that belongs to each node, mm³; 0: no corner of a piece.
    pub(crate) room: Vec<f64>,
    /// The thickness and the direction across at each node.
    pub(crate) node_walls: Vec<Wall>,
    /// The pieces around each node.
    pub(crate) around: Vec<Vec<u32>>,
    /// The nodes beside each other, and room for a matrix.
    pub(crate) pattern: Csr,
    /// The skin, outwards.
    pub(crate) skin: Vec<[u32; 3]>,
    /// Nodes of one body on the skin of another, each with one there and its
    /// share.
    pub(crate) links: Vec<(u32, u32, f64)>,
    /// The nodes of each body.
    pub bodies: Vec<std::ops::Range<usize>>,
}

impl Cavity {
    /// Of a mesh of tetrahedra; of parabolic ones only the corners count.
    pub fn new(mesh: &Mesh) -> Result<Cavity, MouldError> {
        Cavity::joined(&[Room { mesh, round: false }])
    }

    /// Of several bodies: the melt goes from one to the next where they
    /// touch. Their nodes stand one body after the other.
    pub fn joined(rooms: &[Room]) -> Result<Cavity, MouldError> {
        let mut at: Vec<DVec3> = Vec::new();
        let mut pieces = Vec::new();
        let (mut skin, mut walls, mut bodies) = (Vec::<[u32; 3]>::new(), Vec::new(), Vec::new());
        for Room { mesh, round } in rooms {
            let first = at.len();
            at.extend(mesh.nodes.iter().copied().map(DVec3::from));
            let mut own = Vec::with_capacity(mesh.element_count());
            for block in &mesh.blocks {
                for e in 0..block.len() {
                    let c = block.element(e);
                    let nodes = [c[0], c[1], c[2], c[3]];
                    own.push(piece(&at[first..], nodes).ok_or(MouldError::Mesh)?);
                }
            }
            let mut thick = crate::thickness::walls(mesh, &at[first..], &own)?;
            if *round {
                thick.iter_mut().for_each(|w| w.thick *= ROUND);
            }
            walls.extend(thick);
            let shift = |n: u32| n + first as u32;
            own.iter_mut().for_each(|p| p.nodes = p.nodes.map(shift));
            pieces.extend(own);
            skin.extend(skin_of(mesh).into_iter().map(|t| t.map(shift)));
            bodies.push(first..at.len());
        }
        let links = links(rooms, &at, &bodies)?;
        // Between two bodies nothing presses on the mould.
        let inner: std::collections::HashSet<u32> = links.iter().map(|l| l.0).collect();
        skin.retain(|t| !t.iter().all(|n| inner.contains(n)));
        if pieces.is_empty() {
            return Err(MouldError::Mesh);
        }
        let mut around = vec![Vec::new(); at.len()];
        let mut room = vec![0.0; at.len()];
        for (e, p) in (0u32..).zip(&pieces) {
            for n in p.nodes {
                around[n as usize].push(e);
                room[n as usize] += 0.25 * p.volume;
            }
        }
        let pattern = pattern(&mut pieces, &around, &links);
        let node_walls = at_nodes(&pieces, &walls, &around);
        Ok(Cavity {
            at,
            pieces,
            walls,
            room,
            node_walls,
            around,
            pattern,
            skin,
            links,
            bodies,
        })
    }

    pub fn nodes(&self) -> usize {
        self.at.len()
    }

    /// mm³.
    pub fn volume(&self) -> f64 {
        self.pieces.iter().map(|p| p.volume).sum()
    }

    /// The volume that belongs to some nodes, mm³.
    pub fn volume_of(&self, nodes: std::ops::Range<usize>) -> f64 {
        self.room[nodes].iter().sum()
    }

    /// The thickness of the wall at each node, mm; 0 at one that is no
    /// corner of a tetrahedron.
    pub fn thickness(&self) -> Vec<f64> {
        self.node_walls.iter().map(|w| w.thick).collect()
    }

    /// That of node `n` alone.
    pub fn thickness_at(&self, n: usize) -> f64 {
        self.node_walls[n].thick
    }

    /// The part of the volume whose walls are thicker than a fifth of the
    /// way along them: there the flow is not that between two walls.
    pub fn bulky(&self) -> f64 {
        // A wall of the thickness h and the volume V has the sides V / h.
        let whole = self.volume();
        let thick = |w: &Wall| w.thick > 0.2 * (whole / w.thick).sqrt();
        let own = self.pieces.iter().zip(&self.walls);
        let bulky: f64 = own.filter(|(_, w)| thick(w)).map(|(p, _)| p.volume).sum();
        bulky / whole
    }

    /// Which bodies the melt gets to from the nodes `gates`.
    pub fn reached(&self, gates: &[u32]) -> Vec<bool> {
        let mut seen = vec![false; self.nodes()];
        let mut open: Vec<usize> = gates.iter().map(|n| *n as usize).collect();
        while let Some(n) = open.pop() {
            if !std::mem::replace(&mut seen[n], true) {
                open.extend(self.beside(n).iter().map(|m| *m as usize));
            }
        }
        let own = |b: &std::ops::Range<usize>| seen[b.clone()].contains(&true);
        self.bodies.iter().map(own).collect()
    }

    /// The nodes of the skin within `reach` of `place`, or the nearest one.
    pub fn nodes_near(&self, place: DVec3, reach: f64) -> Vec<u32> {
        let mut on: Vec<u32> = self.skin.iter().flatten().copied().collect();
        on.sort_unstable();
        on.dedup();
        let far = |n: &u32| self.at[*n as usize].distance(place);
        let near: Vec<u32> = on.iter().copied().filter(|n| far(n) <= reach).collect();
        match near.is_empty() {
            false => near,
            true => {
                let least = on.into_iter().min_by(|a, b| far(a).total_cmp(&far(b)));
                least.into_iter().collect()
            }
        }
    }

    /// The force of `pressure` (MPa at the nodes) on the half of the mould
    /// that opens along `way`, N.
    pub fn force(&self, pressure: &[f64], way: DVec3) -> f64 {
        let own = |t: &[u32; 3]| {
            let [a, b, c] = t.map(|n| self.at[n as usize]);
            let area = 0.5 * (b - a).cross(c - a).dot(way);
            let p: f64 = t.iter().map(|n| pressure[*n as usize]).sum();
            area.max(0.0) * p / 3.0
        };
        self.skin.iter().map(own).sum()
    }

    /// The area seen along `way`, mm²; what lies behind other walls counts
    /// again.
    pub fn seen(&self, way: DVec3) -> f64 {
        self.force(&vec![1.0; self.nodes()], way)
    }

    /// `values` at the pieces as those at the nodes, by volume; `None` leaves
    /// a piece out.
    pub(crate) fn to_nodes(&self, value: impl Fn(usize) -> Option<DVec3>) -> Vec<DVec3> {
        let own = |list: &Vec<u32>| {
            let (mut sum, mut all) = (DVec3::ZERO, 0.0);
            for e in list {
                if let Some(v) = value(*e as usize) {
                    let volume = self.pieces[*e as usize].volume;
                    sum += volume * v;
                    all += volume;
                }
            }
            match all > 0.0 {
                true => sum / all,
                false => DVec3::ZERO,
            }
        };
        self.around.iter().map(own).collect()
    }

    /// The nodes beside `n`, itself among them.
    pub(crate) fn beside(&self, n: usize) -> &[u32] {
        &self.pattern.indices[self.pattern.indptr[n]..self.pattern.indptr[n + 1]]
    }
}

fn piece(at: &[DVec3], nodes: [u32; 4]) -> Option<Piece> {
    let c = nodes.map(|n| at[n as usize]);
    let [a, b, d] = [c[1] - c[0], c[2] - c[0], c[3] - c[0]];
    let six = a.dot(b.cross(d));
    // Of a flat piece the slopes would have no end.
    if !(six > 0.0) {
        return None;
    }
    let [s1, s2, s3] = [b.cross(d) / six, d.cross(a) / six, a.cross(b) / six];
    Some(Piece {
        nodes,
        volume: six / 6.0,
        slopes: [-(s1 + s2 + s3), s1, s2, s3],
        places: [[0; 4]; 4],
    })
}

/// Where bodies touch: the nodes of each on the skin of the others.
fn links(
    rooms: &[Room],
    at: &[DVec3],
    bodies: &[std::ops::Range<usize>],
) -> Result<Vec<(u32, u32, f64)>, MouldError> {
    let mut out = Vec::new();
    if rooms.len() < 2 {
        return Ok(out);
    }
    let searches = rooms.iter().map(|r| ElementSearch::new(r.mesh));
    let searches: Vec<ElementSearch> = searches
        .collect::<Result<_, _>>()
        .map_err(|_| MouldError::Mesh)?;
    let skins = rooms.iter().zip(bodies).map(|(r, own)| {
        let mut on: Vec<usize> = (skin_of(r.mesh).into_iter().flatten())
            .map(|n| own.start + n as usize)
            .collect();
        on.sort_unstable();
        on.dedup();
        on
    });
    let skins: Vec<Vec<usize>> = skins.collect();
    let size = |b: usize| {
        let own = &at[bodies[b].clone()];
        let lo = own.iter().copied().fold(DVec3::INFINITY, DVec3::min);
        let hi = own.iter().copied().fold(DVec3::NEG_INFINITY, DVec3::max);
        (hi - lo).min_element()
    };
    for a in 0..rooms.len() {
        for b in 0..rooms.len() {
            if a == b {
                continue;
            }
            let near = TOUCH * size(a).min(size(b));
            for n in &skins[b] {
                let Some(place) = searches[a].nearest_on_skin(at[*n].to_array()) else {
                    continue;
                };
                if place.distance > near {
                    continue;
                }
                // Of a parabolic element the corners alone.
                for (k, share) in place.at.iter().enumerate() {
                    let block = &rooms[a].mesh.blocks;
                    let m = corner(block, place.element, k);
                    if *share > 1e-6 {
                        out.push((*n as u32, m + bodies[a].start as u32, *share));
                    }
                }
            }
        }
    }
    Ok(out)
}

/// Corner `k` of element `e`, counted through the blocks.
fn corner(blocks: &[kangal_field::ElementBlock], mut e: usize, k: usize) -> u32 {
    for b in blocks {
        if e < b.len() {
            return b.element(e)[k];
        }
        e -= b.len();
    }
    unreachable!("the search names elements of the mesh")
}

/// The matrix of the nodes beside each other, and where each piece adds to it.
fn pattern(pieces: &mut [Piece], around: &[Vec<u32>], links: &[(u32, u32, f64)]) -> Csr {
    let mut out = Csr {
        nrows: around.len(),
        ncols: around.len(),
        indptr: vec![0],
        indices: Vec::new(),
        vals: Vec::new(),
    };
    let mut joined = vec![Vec::new(); around.len()];
    for (a, b, _) in links {
        joined[*a as usize].push(*b);
        joined[*b as usize].push(*a);
    }
    for (own, more) in around.iter().zip(&joined) {
        let mut row: Vec<u32> = own.iter().flat_map(|e| pieces[*e as usize].nodes).collect();
        row.extend(more);
        row.sort_unstable();
        row.dedup();
        out.indices.extend(row);
        out.indptr.push(out.indices.len());
    }
    out.vals = vec![0.0; out.indices.len()];
    for p in pieces {
        let of = |r: usize, c: usize| {
            let there = out.position(p.nodes[r] as usize, p.nodes[c] as usize);
            there.expect("corners of one piece are beside each other") as u32
        };
        p.places = std::array::from_fn(|r| std::array::from_fn(|c| of(r, c)));
    }
    out
}

/// The faces that belong to one tetrahedron, by their corners.
fn skin_of(mesh: &Mesh) -> Vec<[u32; 3]> {
    let blocks = 0..mesh.blocks.len();
    let of = |b: usize| {
        let faces = mesh.boundary_faces(b).into_iter();
        faces.map(move |(e, side)| {
            let own = mesh.blocks[b].element(e);
            kangal_field::TET_FACES[side].map(|i| own[i])
        })
    };
    blocks.flat_map(of).collect()
}

fn at_nodes(pieces: &[Piece], walls: &[Wall], around: &[Vec<u32>]) -> Vec<Wall> {
    let own = |list: &Vec<u32>| {
        let (mut thick, mut all) = (0.0, 0.0);
        let mut across = DVec3::ZERO;
        for e in list {
            let (p, w) = (&pieces[*e as usize], &walls[*e as usize]);
            thick += p.volume * w.thick;
            // Which of the two sides a direction points to says nothing.
            let sign = if across.dot(w.across) < 0.0 {
                -1.0
            } else {
                1.0
            };
            across += sign * p.volume * w.across;
            all += p.volume;
        }
        match all > 0.0 {
            true => Wall {
                thick: thick / all,
                across: across.normalize_or_zero(),
            },
            false => Wall {
                thick: 0.0,
                across: DVec3::ZERO,
            },
        }
    };
    around.iter().map(own).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_field::generate::{box_tet4, linspace};

    fn plate() -> Cavity {
        let mesh = box_tet4(
            &linspace(0.0, 40.0, 20),
            &linspace(0.0, 30.0, 15),
            &[0.0, 2.0],
        );
        Cavity::new(&mesh).unwrap()
    }

    #[test]
    fn a_plate_has_its_volume_its_walls_and_its_sides() {
        let c = plate();
        assert!((c.volume() - 2400.0).abs() < 1e-9);
        assert!((c.room.iter().sum::<f64>() - 2400.0).abs() < 1e-9);
        assert!((c.seen(DVec3::Z) - 1200.0).abs() < 1e-9);
        assert!((c.force(&vec![10.0; c.nodes()], DVec3::X) - 600.0).abs() < 1e-9);
        assert_eq!(c.bulky(), 0.0);
        // The corner and the next one along each axis.
        assert_eq!(c.nodes_near(DVec3::ZERO, 2.1).len(), 4);
        assert_eq!(c.nodes_near(DVec3::new(9.1, 0.2, 9.0), 0.1).len(), 1);
    }
}
