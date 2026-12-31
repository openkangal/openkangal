// SPDX-License-Identifier: AGPL-3.0-or-later
//! The mesh of the last way as every other: numbered, with the sets of the
//! faces and edges of the part. Its sides are flat: middle nodes lie in the
//! middle of their edges.
//!
//! Design: `docs/design/mesh-in-any-case.md`.

use super::cut::{Side, Tets};
use super::edges::Fit;
use crate::quality::angles;
use crate::{HashMap, MeshOptions, MeshStats, NodeOn, Order, VolumeMesh};
use glam::DVec3;
use kangal_field::{edge_node, ElementBlock, ElementType, Mesh, TET_EDGES, TET_FACES};
use std::collections::{BTreeMap, BTreeSet};

fn pair(a: u32, b: u32) -> (u32, u32) {
    (a.min(b), a.max(b))
}

/// The edge of the part an edge of the mesh lies on, where both its ends do:
/// `ends` tells the corners an edge of the part ends at.
pub(super) fn edge_under(
    on: &HashMap<u32, NodeOn>,
    ends: &HashMap<usize, [usize; 2]>,
    a: u32,
    b: u32,
) -> Option<usize> {
    let has = |e: usize, corner: usize| ends.get(&e).is_some_and(|c| c.contains(&corner));
    match (on.get(&a)?, on.get(&b)?) {
        (NodeOn::Edge(e), NodeOn::Edge(f)) => (e == f).then_some(*e),
        (NodeOn::Edge(e), NodeOn::Vertex(v)) | (NodeOn::Vertex(v), NodeOn::Edge(e)) => {
            has(*e, *v).then_some(*e)
        }
        // A short edge without a corner of the mesh between its ends.
        (NodeOn::Vertex(v), NodeOn::Vertex(w)) => {
            let mut all: Vec<usize> = ends.keys().copied().collect();
            all.sort_unstable();
            all.into_iter()
                .find(|e| v != w && has(*e, *v) && has(*e, *w))
        }
        _ => None,
    }
}

/// The edges of the mesh's skin that lie on edges of the part.
pub(super) fn on_edges(
    sides: &[Side],
    fit: &Fit,
    ends: &HashMap<usize, [usize; 2]>,
) -> BTreeMap<(u32, u32), usize> {
    let mut out = BTreeMap::new();
    // An edge of the part lies between two faces: so does one of the mesh.
    let mut faces: HashMap<(u32, u32), u32> = HashMap::default();
    for (s, &face) in sides.iter().zip(&fit.faces) {
        for k in 0..3 {
            let (a, b) = pair(s.nodes[k], s.nodes[(k + 1) % 3]);
            let first = *faces.entry((a, b)).or_insert(face);
            if first != face {
                if let Some(e) = edge_under(&fit.on, ends, a, b) {
                    out.insert((a, b), e);
                }
            }
        }
    }
    out
}

pub(super) fn output(
    made: &Tets,
    sides: &[Side],
    fit: &Fit,
    edges: &BTreeMap<(u32, u32), usize>,
    opts: &MeshOptions,
) -> VolumeMesh {
    let mut nodes: Vec<[f64; 3]> = made.points.iter().map(|p| p.to_array()).collect();
    let mut node_on = vec![NodeOn::Interior; nodes.len()];
    let mut face_of_edge: HashMap<(u32, u32), u32> = HashMap::default();
    for (s, &face) in sides.iter().zip(&fit.faces) {
        for k in 0..3 {
            let (a, b) = (s.nodes[k], s.nodes[(k + 1) % 3]);
            node_on[a as usize] = NodeOn::Face(face as usize);
            face_of_edge.insert(pair(a, b), face);
        }
    }
    for (v, on) in &fit.on {
        node_on[*v as usize] = *on;
    }
    let corners: Vec<u32> = made.tets.iter().flatten().copied().collect();
    let flat = Mesh {
        nodes: nodes.clone(),
        blocks: vec![ElementBlock {
            ty: ElementType::Tet4,
            conn: corners.clone(),
        }],
        ..Mesh::default()
    };
    let (min_dihedral, max_dihedral, max_radius_edge, below_10_deg) = angles(&flat);

    let mut mids: HashMap<(u32, u32), u32> = HashMap::default();
    let (ty, conn) = match opts.order {
        Order::Linear => (ElementType::Tet4, corners),
        Order::Quadratic => {
            for (a, b) in made.edges() {
                let middle: DVec3 = (made.points[a as usize] + made.points[b as usize]) / 2.0;
                mids.insert((a, b), nodes.len() as u32);
                nodes.push(middle.to_array());
                let face = face_of_edge.get(&(a, b)).map(|f| NodeOn::Face(*f as usize));
                let edge = edges.get(&(a, b)).map(|e| NodeOn::Edge(*e));
                node_on.push(edge.or(face).unwrap_or(NodeOn::Interior));
            }
            let mut conn = Vec::with_capacity(10 * made.tets.len());
            for t in &made.tets {
                conn.extend_from_slice(t);
                conn.extend(TET_EDGES.map(|(a, b)| mids[&pair(t[a], t[b])]));
            }
            (ElementType::Tet10, conn)
        }
    };
    let mut mesh = Mesh {
        nodes,
        blocks: vec![ElementBlock { ty, conn }],
        ..Mesh::default()
    };
    face_sets(&mut mesh, sides, &fit.faces, opts);
    edge_sets(&mut mesh, made, fit, edges, &mids, opts);
    let stats = MeshStats {
        nodes: mesh.nodes.len(),
        tets: made.tets.len(),
        boundary_triangles: sides.len(),
        min_dihedral,
        max_dihedral,
        max_radius_edge,
        below_10_deg,
        min_jacobian_ratio: 1.0,
        seconds: [0.0; 5],
        notes: Vec::new(),
    };
    VolumeMesh {
        mesh,
        node_on,
        proximity: None,
        stats,
    }
}

fn face_sets(mesh: &mut Mesh, sides: &[Side], faces: &[u32], opts: &MeshOptions) {
    let mut by_face: BTreeMap<u32, Vec<(u32, u8)>> = BTreeMap::new();
    for (s, &face) in sides.iter().zip(faces) {
        by_face.entry(face).or_default().push((s.tet, s.side));
    }
    let per_element = mesh.blocks[0].ty.node_count();
    for (face, own) in by_face {
        let name = opts.face_name(face as usize);
        let (mut nodes, mut elements) = (BTreeSet::new(), BTreeSet::new());
        for &(e, side) in &own {
            let from = e as usize * per_element;
            let c = &mesh.blocks[0].conn[from..from + per_element];
            let f = TET_FACES[side as usize];
            nodes.extend(f.map(|i| c[i]));
            if per_element == 10 {
                nodes.extend([0, 1, 2].map(|j| c[edge_node(f[j], f[(j + 1) % 3])]));
            }
            elements.insert(e);
        }
        mesh.node_sets
            .insert(name.clone(), nodes.into_iter().collect());
        (mesh.element_sets).insert(name.clone(), elements.into_iter().collect());
        mesh.side_sets.insert(name, own);
    }
}

fn edge_sets(
    mesh: &mut Mesh,
    made: &Tets,
    fit: &Fit,
    edges: &BTreeMap<(u32, u32), usize>,
    mids: &HashMap<(u32, u32), u32>,
    opts: &MeshOptions,
) {
    let mut own: BTreeMap<usize, (BTreeSet<u32>, BTreeSet<u32>)> = BTreeMap::new();
    for (&(a, b), &edge) in edges {
        let nodes = &mut own.entry(edge).or_default().0;
        nodes.extend([a, b]);
        nodes.extend(mids.get(&(a, b)));
    }
    // Also those with a neighbour on it that no side of the mesh joins them to.
    for (v, on) in &fit.on {
        if let NodeOn::Edge(edge) = on {
            own.entry(*edge).or_default().0.insert(*v);
        }
    }
    if own.is_empty() {
        return;
    }
    for (e, t) in made.tets.iter().enumerate() {
        for (a, b) in TET_EDGES {
            if let Some(edge) = edges.get(&pair(t[a], t[b])) {
                own.entry(*edge).or_default().1.insert(e as u32);
            }
        }
    }
    for (edge, (nodes, elements)) in own {
        let name = opts.edge_name(edge);
        mesh.node_sets
            .insert(name.clone(), nodes.into_iter().collect());
        mesh.element_sets
            .insert(name, elements.into_iter().collect());
    }
}
