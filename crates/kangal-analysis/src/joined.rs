// SPDX-License-Identifier: AGPL-3.0-or-later
//! The meshes of several bodies as one, to look at and to judge together
//! (docs/design/analysis-bodies.md, "Meshes"). It is not computed on: its
//! bodies are not connected.

use crate::meshed::Meshed;
use kangal_field::Mesh;
use kangal_volmesh::MeshStats;

impl Meshed {
    /// `parts` with their names, which go before their notes.
    pub fn joined(parts: &[(&str, &Meshed)]) -> Meshed {
        let mut mesh = Mesh::default();
        let mut stats = MeshStats {
            min_dihedral: f64::INFINITY,
            min_jacobian_ratio: f64::INFINITY,
            ..MeshStats::default()
        };
        let mut unmet = Vec::new();
        for (name, part) in parts {
            append(&mut mesh, &part.mesh);
            add_stats(&mut stats, part.stats());
            let notes = part.notes().iter().map(|n| format!("{name}: {n}"));
            stats.notes.extend(notes);
            unmet.extend_from_slice(part.unmet());
        }
        Meshed::from_parts(mesh, stats, unmet)
    }
}

/// Adds the elements of `part`; blocks of one type stay one block.
fn append(to: &mut Mesh, part: &Mesh) {
    let first = to.nodes.len() as u32;
    to.nodes.extend_from_slice(&part.nodes);
    for block in &part.blocks {
        let conn = block.conn.iter().map(|n| n + first);
        match to.blocks.iter_mut().find(|b| b.ty == block.ty) {
            Some(own) => own.conn.extend(conn),
            None => to.blocks.push(kangal_field::ElementBlock {
                ty: block.ty,
                conn: conn.collect(),
            }),
        }
    }
}

fn add_stats(to: &mut MeshStats, part: &MeshStats) {
    to.nodes += part.nodes;
    to.tets += part.tets;
    to.boundary_triangles += part.boundary_triangles;
    to.min_dihedral = to.min_dihedral.min(part.min_dihedral);
    to.max_dihedral = to.max_dihedral.max(part.max_dihedral);
    to.max_radius_edge = to.max_radius_edge.max(part.max_radius_edge);
    to.below_10_deg += part.below_10_deg;
    to.min_jacobian_ratio = to.min_jacobian_ratio.min(part.min_jacobian_ratio);
    for (sum, s) in to.seconds.iter_mut().zip(part.seconds) {
        *sum += s;
    }
}
