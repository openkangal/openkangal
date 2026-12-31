// SPDX-License-Identifier: AGPL-3.0-or-later
//! The `kangal-field` mesh: inside tets renumbered, Tet10 mid nodes (placed
//! by [`crate::curved`]), node, element and side sets by B-rep face and edge
//! name, and the quality statistics. Design:
//! `docs/design/simulation-core.md`.

use crate::delaunay::NONE;
use crate::failure::FailedIn;
use crate::mesher::{Mesher, On};
use crate::quality::{angles, scaled_jacobian};
use crate::skin::ekey;
use crate::untangle::untangle;
use crate::HashMap;
use crate::{MeshError, MeshStats, NodeOn, Order, VolumeMesh};
use glam::DVec3;
use kangal_field::{ElementBlock, ElementType, Mesh, TET_EDGES, TET_FACES};
use std::collections::{BTreeMap, BTreeSet};

/// The scaled Jacobian an element of a finished mesh is above.
const FOLDED: f64 = 0.02;

fn on_to_node(on: On) -> NodeOn {
    match on {
        On::Vertex(v) => NodeOn::Vertex(v as usize),
        On::Edge(e) => NodeOn::Edge(e as usize),
        On::Face(f) => NodeOn::Face(f as usize),
        On::Interior | On::Super => NodeOn::Interior,
    }
}

impl Mesher<'_> {
    /// No element of the mesh is folded or without volume: the first would end the
    /// computation on it, with a number that says nothing to anyone.
    fn check_sound(
        &self,
        tets: &[[u32; 4]],
        nodes: &[[f64; 3]],
        conn: &[u32],
    ) -> Result<(), MeshError> {
        for (n, (t, own)) in tets.iter().zip(conn.chunks_exact(10)).enumerate() {
            if n % 4096 == 0 {
                self.opts.check_stop()?;
            }
            let x = std::array::from_fn(|i| DVec3::from(nodes[own[i] as usize]));
            if scaled_jacobian(&x) <= FOLDED {
                return Err(self.fail_between(FailedIn::Quality, t, "an element stays folded"));
            }
        }
        Ok(())
    }

    pub(crate) fn output(&self) -> Result<VolumeMesh, MeshError> {
        let tets: Vec<[u32; 4]> = self
            .dt
            .tets
            .iter()
            .filter(|t| t.alive && t.inside)
            .map(|t| t.v)
            .collect();
        if tets.is_empty() {
            return Err(MeshError::Recovery("no tet inside the solid".into()));
        }
        // Node numbering by vertex id.
        let mut used: Vec<u32> = tets.iter().flatten().copied().collect();
        used.sort_unstable();
        used.dedup();
        let mut map = vec![NONE; self.dt.pts.len()];
        let mut nodes = Vec::with_capacity(used.len());
        let mut node_on = Vec::with_capacity(used.len());
        for (i, &v) in used.iter().enumerate() {
            map[v as usize] = i as u32;
            nodes.push(self.pt(v).to_array());
            node_on.push(on_to_node(self.on[v as usize]));
        }
        let corners: Vec<[u32; 4]> = tets.iter().map(|t| t.map(|v| map[v as usize])).collect();

        // Side sets from the subfaces.
        let mut side_by_face: BTreeMap<u32, Vec<(u32, u8)>> = BTreeMap::new();
        for (e, t) in tets.iter().enumerate() {
            for (k, f) in TET_FACES.iter().enumerate() {
                let key = crate::delaunay::face_key([t[f[0]], t[f[1]], t[f[2]]]);
                if let Some(&s) = self.sub_key.get(&key) {
                    let face = self.subs[s as usize].face;
                    side_by_face
                        .entry(face)
                        .or_default()
                        .push((e as u32, k as u8));
                }
            }
        }
        let boundary_triangles: usize = side_by_face.values().map(Vec::len).sum();

        let mut mesh = Mesh {
            nodes,
            ..Mesh::default()
        };
        let mut conn: Vec<u32> = Vec::new();
        let mut min_jac = 1.0;
        let mut notes = self.notes.clone();
        if self.joined_off.abs() > 0.001 {
            let percent = 100.0 * self.joined_off;
            notes.push(format!(
                "the faces joined for the mesh change the volume by {percent:+.1} %"
            ));
        }
        // Mid nodes: (edge key in vertex ids) -> node id.
        let mut mids: HashMap<(u32, u32), u32> = HashMap::default();
        match self.opts.order {
            Order::Linear => {
                for c in &corners {
                    conn.extend_from_slice(c);
                }
            }
            Order::Quadratic => {
                let mut straight: Vec<DVec3> = Vec::new();
                for (n, t) in tets.iter().enumerate() {
                    if n % 256 == 0 {
                        self.opts.check_stop()?;
                    }
                    for &(a, b) in &TET_EDGES {
                        let key = ekey(t[a], t[b]);
                        if mids.contains_key(&key) {
                            continue;
                        }
                        let (pa, pb) = (self.pt(key.0), self.pt(key.1));
                        let mid = (pa + pb) * 0.5;
                        let (p, on) = self.mid_point(key, mid);
                        mids.insert(key, mesh.nodes.len() as u32);
                        mesh.nodes.push(p.to_array());
                        node_on.push(on);
                        straight.push(mid);
                    }
                }
                let first_mid = used.len();
                for t in &tets {
                    conn.extend(t.iter().map(|&v| map[v as usize]));
                    for &(a, b) in &TET_EDGES {
                        conn.push(mids[&ekey(t[a], t[b])]);
                    }
                }
                let free: Vec<bool> = node_on[first_mid..]
                    .iter()
                    .map(|on| *on == NodeOn::Interior)
                    .collect();
                let u = untangle(&mut mesh.nodes, &conn, &straight, first_mid, &free);
                min_jac = u.worst;
                self.check_sound(&tets, &mesh.nodes, &conn)?;
                if let Some(&n) = u.pulled.first() {
                    let place = match node_on[n as usize] {
                        NodeOn::Edge(e) => self.opts.edge_name(e),
                        NodeOn::Face(f) => self.opts.face_name(f),
                        _ => String::new(),
                    };
                    let [x, y, z] = mesh.nodes[n as usize];
                    notes.push(format!(
                        "{} mid-side nodes lie beside the exact geometry to keep their elements \
                         valid, the first on {place} near ({x:.3}, {y:.3}, {z:.3})",
                        u.pulled.len()
                    ));
                }
            }
        }
        let ty = match self.opts.order {
            Order::Linear => ElementType::Tet4,
            Order::Quadratic => ElementType::Tet10,
        };
        mesh.blocks.push(ElementBlock { ty, conn });
        let nn = ty.node_count();

        // Face sets.
        for (&face, sides) in &side_by_face {
            let name = self.opts.face_name(face as usize);
            let mut nset = BTreeSet::new();
            let mut eset = BTreeSet::new();
            for &(e, k) in sides {
                let c = &mesh.blocks[0].conn[e as usize * nn..(e as usize + 1) * nn];
                let f = TET_FACES[k as usize];
                for &i in &f {
                    nset.insert(c[i]);
                }
                if ty == ElementType::Tet10 {
                    for j in 0..3 {
                        nset.insert(c[kangal_field::edge_node(f[j], f[(j + 1) % 3])]);
                    }
                }
                eset.insert(e);
            }
            mesh.node_sets
                .insert(name.clone(), nset.into_iter().collect());
            mesh.element_sets
                .insert(name.clone(), eset.into_iter().collect());
            mesh.side_sets.insert(name, sides.clone());
        }
        // A load on a face that was joined acts on what took its place, which has
        // the same load: its own set is there, with nothing in it.
        for &face in &self.gone {
            if self.opts.joined.on(face).next().is_some() {
                let name = self.opts.face_name(face);
                mesh.node_sets.entry(name.clone()).or_default();
                mesh.element_sets.entry(name.clone()).or_default();
                mesh.side_sets.entry(name).or_default();
            }
        }
        // Edge sets.
        let mut edge_elems: HashMap<(u32, u32), Vec<u32>> = HashMap::default();
        for (e, t) in tets.iter().enumerate() {
            for &(a, b) in &TET_EDGES {
                let key = ekey(t[a], t[b]);
                if self.seg_key.contains_key(&key) {
                    edge_elems.entry(key).or_default().push(e as u32);
                }
            }
        }
        let mut by_edge: BTreeMap<u32, (BTreeSet<u32>, BTreeSet<u32>)> = BTreeMap::new();
        for s in self.segs.iter().filter(|s| s.alive) {
            let (a, b) = (s.v[0], s.v[1]);
            if self.solid.edges[s.edge as usize].seam || map[a as usize] == NONE {
                continue;
            }
            let entry = by_edge.entry(s.edge).or_default();
            entry.0.insert(map[a as usize]);
            entry.0.insert(map[b as usize]);
            if let Some(&m) = mids.get(&ekey(a, b)) {
                entry.0.insert(m);
            }
            if let Some(es) = edge_elems.get(&ekey(a, b)) {
                entry.1.extend(es.iter().copied());
            }
        }
        for (edge, (ns, es)) in by_edge {
            let name = self.opts.edge_name(edge as usize);
            mesh.node_sets
                .insert(name.clone(), ns.into_iter().collect());
            mesh.element_sets.insert(name, es.into_iter().collect());
        }

        let corner_mesh = Mesh {
            nodes: mesh.nodes.clone(),
            blocks: vec![ElementBlock {
                ty: ElementType::Tet4,
                conn: corners.iter().flatten().copied().collect(),
            }],
            ..Mesh::default()
        };
        let (lo, hi, re, bad) = angles(&corner_mesh);
        let stats = MeshStats {
            nodes: mesh.nodes.len(),
            tets: corners.len(),
            boundary_triangles,
            min_dihedral: lo,
            max_dihedral: hi,
            max_radius_edge: re,
            below_10_deg: bad,
            min_jacobian_ratio: min_jac,
            seconds: [0.0; 5],
            notes,
        };
        Ok(VolumeMesh {
            mesh,
            node_on,
            proximity: self.proximity.clone(),
            stats,
        })
    }
}
