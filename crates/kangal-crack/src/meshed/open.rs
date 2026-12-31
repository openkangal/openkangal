// SPDX-License-Identifier: AGPL-3.0-or-later
//! Opens a crack along the sides of elements that lie in it, and writes the
//! mesh with parabolic elements whose middle nodes at the front stand near
//! the quarter, which lets the strain grow without bound towards it
//! (R. S. Barsoum 1976; R. D. Henshell and K. G. Shaw 1975).

use super::contour::Contour;
use super::cut::Cut;
use super::net::{edge, triangle, Edge, Net, Triangle};
use super::smooth::front_edges;
use super::{Cracked, FrontPiece};
use crate::error::CrackError;
use glam::DVec3;
use kangal_field::{
    edge_node, local_slopes, ElementBlock, ElementType, Mesh, TET_EDGES, TET_FACES,
};
use std::collections::{BTreeMap, BTreeSet};

/// The middle nodes at the front, as a part of the way from it. At exactly a
/// quarter the strain at the front would have no value there, and the stress
/// at the nodes could not be told; so near to it K1 is the same to 0.1 %.
const QUARTER: f64 = 0.27;

const COARSE: &str =
    "the crack is too small for these elements: take smaller ones at its front, or a larger crack";

pub(super) fn open(net: Net, contour: &Contour, cut: &Cut) -> Result<Cracked, CrackError> {
    let front = front_edges(&net, contour, cut);
    let faces = crack_faces(&net, contour, cut);
    let inner: BTreeSet<u32> = faces.iter().flatten().copied().collect();
    let inner: BTreeSet<u32> = inner.into_iter().filter(|n| !cut.is_front(*n)).collect();
    if front.is_empty() || inner.is_empty() {
        return Err(CrackError::Mesh(COARSE.into()));
    }
    let worst = (0..net.tets.len() as u32).map(|t| net.quality(t));
    let worst = worst.fold(f64::INFINITY, f64::min);
    if !(worst > 0.0) {
        return Err(CrackError::Mesh(
            "no mesh was found around this crack: move it a little or change the size of the \
             elements at its front"
                .into(),
        ));
    }
    let area = |t: &Triangle| {
        let [a, b, c] = t.map(|n| net.node(n));
        0.5 * (b - a).cross(c - a).length()
    };
    let area = faces.iter().map(area).sum();
    let sides = sides_on(&net, &faces);
    let place = |n: u32| contour.near(net.node(n)).along;
    let pieces = front.iter().map(|&(a, b)| FrontPiece {
        ends: [net.node(a), net.node(b)],
        nodes: [a, b],
        along: [place(a), place(b)],
    });
    let pieces = pieces.collect();
    // The nodes above the crack are new ones.
    let mut nodes = net.nodes.clone();
    let mut tets = net.tets.clone();
    for n in &inner {
        let new = nodes.len() as u32;
        nodes.push(net.node(*n));
        for t in &net.at[*n as usize] {
            let above: f64 = net.corners(*t).iter().map(|p| contour.height(*p)).sum();
            if above > 0.0 {
                let own = &mut tets[*t as usize];
                *own = own.map(|o| if o == *n { new } else { o });
            }
        }
    }
    let middles = Middles {
        curved: &net,
        cut,
        found: BTreeMap::new(),
    };
    let mut mesh = middles.parabolic(nodes, &tets);
    add_sets(&net, &mut mesh);
    Ok(Cracked {
        mesh,
        front: pieces,
        area,
        sides,
        worst,
    })
}

fn crack_faces(net: &Net, contour: &Contour, cut: &Cut) -> BTreeSet<Triangle> {
    let sides = net.tets.iter().flat_map(|t| {
        let side = |f: [usize; 3]| triangle(f.map(|i| t[i]));
        TET_FACES.map(side)
    });
    let flat = sides.filter(|t| t.iter().all(|n| cut.plane.contains_key(n)));
    flat.filter(|t| cut.is_crack(net, contour, *t)).collect()
}

/// The sides of the elements above and below that lie on `faces`.
fn sides_on(net: &Net, faces: &BTreeSet<Triangle>) -> Vec<(u32, u8)> {
    let mut out = Vec::with_capacity(2 * faces.len());
    for (e, t) in net.tets.iter().enumerate() {
        for (side, f) in TET_FACES.iter().enumerate() {
            if faces.contains(&triangle(f.map(|i| t[i]))) {
                out.push((e as u32, side as u8));
            }
        }
    }
    out
}

struct Middles<'a> {
    curved: &'a Net,
    cut: &'a Cut,
    /// By the nodes after opening.
    found: BTreeMap<Edge, u32>,
}

impl Middles<'_> {
    /// `tets` are those of the net, some with nodes that were doubled.
    fn parabolic(mut self, nodes: Vec<DVec3>, tets: &[[u32; 4]]) -> Mesh {
        let mut mesh = Mesh {
            nodes: nodes.into_iter().map(|p| p.to_array()).collect(),
            ..Mesh::default()
        };
        let mut conn = Vec::with_capacity(10 * tets.len());
        for (own, new) in self.curved.tets.iter().zip(tets) {
            let start = conn.len();
            conn.extend(new);
            for (a, b) in TET_EDGES {
                let key = edge(new[a], new[b]);
                let id = *self.found.entry(key).or_insert_with(|| {
                    let t = part(self.cut, own[a], own[b]);
                    let p = self.curved.on_edge((own[a], own[b]), t);
                    mesh.nodes.push(p.to_array());
                    mesh.nodes.len() as u32 - 1
                });
                conn.push(id);
            }
            if is_folded(&mesh, &conn[start..]) {
                self.straighten(&mut mesh, own, &conn[start..]);
            }
        }
        mesh.blocks = vec![ElementBlock {
            ty: ElementType::Tet10,
            conn,
        }];
        mesh
    }

    /// Puts the middles of the curved edges of an element in line.
    fn straighten(&self, mesh: &mut Mesh, own: &[u32; 4], conn: &[u32]) {
        for (k, (a, b)) in TET_EDGES.into_iter().enumerate() {
            if self.curved.middles.contains_key(&edge(own[a], own[b])) {
                let [p, q] = [own[a], own[b]].map(|n| self.curved.node(n));
                let t = part(self.cut, own[a], own[b]);
                mesh.nodes[conn[4 + k] as usize] = p.lerp(q, t).to_array();
            }
        }
    }
}

/// Where on the way from `a` to `b` the middle node stands.
fn part(cut: &Cut, a: u32, b: u32) -> f64 {
    match (cut.is_front(a), cut.is_front(b)) {
        (true, false) => QUARTER,
        (false, true) => 1.0 - QUARTER,
        _ => 0.5,
    }
}

/// Does the element turn inside out at a corner?
fn is_folded(mesh: &Mesh, conn: &[u32]) -> bool {
    let corner = |i: usize| {
        let mut l = [0.0; 4];
        l[i] = 1.0;
        let slopes = local_slopes(ElementType::Tet10, &l);
        let mut by = [DVec3::ZERO; 3];
        for (n, slope) in conn.iter().zip(slopes) {
            let p = DVec3::from(mesh.nodes[*n as usize]);
            for (sum, s) in by.iter_mut().zip(slope) {
                *sum += p * s;
            }
        }
        by[0].dot(by[1].cross(by[2]))
    };
    (0..4).any(|i| corner(i) <= 0.0)
}

/// The sides and nodes of the faces of the part again, by their names.
fn add_sets(net: &Net, mesh: &mut Mesh) {
    let mut sides: Vec<Vec<(u32, u8)>> = vec![Vec::new(); net.names.len()];
    for (e, t) in net.tets.iter().enumerate() {
        for (side, f) in TET_FACES.iter().enumerate() {
            for set in net
                .skin
                .get(&triangle(f.map(|i| t[i])))
                .into_iter()
                .flatten()
            {
                sides[*set as usize].push((e as u32, side as u8));
            }
        }
    }
    for (name, sides) in net.names.iter().zip(sides) {
        let mut nodes = BTreeSet::new();
        for &(e, side) in &sides {
            let conn = mesh.blocks[0].element(e as usize);
            let f = TET_FACES[side as usize];
            nodes.extend(f.map(|i| conn[i]));
            nodes.extend([0, 1, 2].map(|i| conn[edge_node(f[i], f[(i + 1) % 3])]));
        }
        let elements: BTreeSet<u32> = sides.iter().map(|s| s.0).collect();
        let elements = elements.into_iter().collect();
        mesh.node_sets
            .insert(name.clone(), nodes.into_iter().collect());
        mesh.element_sets.insert(name.clone(), elements);
        mesh.side_sets.insert(name.clone(), sides);
    }
}
