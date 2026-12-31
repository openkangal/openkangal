// SPDX-License-Identifier: AGPL-3.0-or-later
//! A Generative Texture result as bytes: its mesh and what is said of it.
//! The expression it was made of is left out (build/bound.rs makes it again
//! when something reads it).

use crate::implicit::{stand_in, Made, Param};
use glam::DVec3;
use kangal_kernel::stored::{Damaged, Reader, Writer};
use kangal_mesh::{MeshBody, Topology};
use std::sync::Arc;

pub(super) fn write(w: &mut Writer, m: &Made) {
    w.vec3(m.bounds.0);
    w.vec3(m.bounds.1);
    w.index(m.mesh.positions.len());
    m.mesh.positions.iter().for_each(|p| w.vec3(*p));
    w.index(m.mesh.triangles.len());
    m.mesh.triangles.iter().flatten().for_each(|v| w.u32(*v));
    for n in counts(&m.topology) {
        w.index(n);
    }
    w.f64(m.cell);
    w.f64(m.deviation);
    w.flag(m.coarse_for.is_some());
    if let Some(wall) = m.coarse_for {
        w.f64(wall);
    }
    w.index(m.params.len());
    for p in &m.params {
        w.text(&p.name);
        w.f64(p.value);
    }
    w.index(m.warnings.len());
    m.warnings.iter().for_each(|t| w.text(t));
    w.flag(m.chained);
    w.flag(m.mesh_only);
}

pub(super) fn read(r: &mut Reader) -> Result<Made, Damaged> {
    let bounds: (DVec3, DVec3) = (r.vec3()?, r.vec3()?);
    let positions = r.list(24, |r| r.vec3())?;
    let triangles = r.list(12, |r| {
        let t = [r.u32()?, r.u32()?, r.u32()?];
        let there = t.iter().all(|v| (*v as usize) < positions.len());
        there
            .then_some(t)
            .ok_or(Damaged("a triangle without a corner"))
    })?;
    let mut n = [0; 7];
    for x in &mut n {
        *x = usize::try_from(r.number()?).map_err(|_| Damaged("a number too large"))?;
    }
    let (cell, deviation) = (r.f64()?, r.f64()?);
    let coarse_for = r.flag()?.then(|| r.f64()).transpose()?;
    // A mesh that nothing was meshed for has a cell of 0.
    if cell < 0.0 || deviation < 0.0 || coarse_for.is_some_and(|wall| wall <= 0.0) {
        return Err(Damaged("sizes of a texture below 0"));
    }
    let params = r.list(9, |r| {
        Ok(Param {
            name: r.text()?.to_owned(),
            value: r.f64()?,
        })
    })?;
    let warnings = r.list(1, |r| Ok(r.text()?.to_owned()))?;
    let (chained, mesh_only) = (r.flag()?, r.flag()?);
    let (graph, root) = stand_in(bounds).ok_or(Damaged("a box that is none"))?;
    let told = Topology {
        vertices: n[0],
        triangles: n[1],
        boundary_edges: n[2],
        non_manifold_edges: n[3],
        misoriented_edges: n[4],
        non_manifold_vertices: n[5],
        degenerate: n[6],
    };
    let mesh = MeshBody {
        positions,
        triangles,
    };
    // Counts that cannot be true are counted again: whether a texture is
    // closed is told to people by them.
    let topology = match mesh.may_have(&told) {
        true => told,
        false => mesh.written().topology(),
    };
    Ok(Made {
        graph,
        root,
        bounds,
        mesh: Arc::new(mesh),
        topology,
        cell,
        coarse_for,
        deviation,
        params,
        warnings,
        chained,
        mesh_only,
        sources: Vec::new(),
        // A mesh and nothing else has no expression to lack.
        unbound: !mesh_only,
    })
}

fn counts(t: &Topology) -> [usize; 7] {
    [
        t.vertices,
        t.triangles,
        t.boundary_edges,
        t.non_manifold_edges,
        t.misoriented_edges,
        t.non_manifold_vertices,
        t.degenerate,
    ]
}
