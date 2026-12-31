// SPDX-License-Identifier: AGPL-3.0-or-later
//! The display mesh as bytes: every point once, triangles and lines by the
//! numbers of their points.

use super::bytes::{Damaged, Reader, Writer};
use crate::geom::{Mesh, Tri};
use glam::DVec3;
use std::collections::HashMap;

#[derive(Default)]
struct Points {
    index: HashMap<[u64; 3], usize>,
    all: Vec<DVec3>,
}

impl Points {
    fn put(&mut self, p: DVec3) -> usize {
        *self
            .index
            .entry(p.to_array().map(f64::to_bits))
            .or_insert_with(|| {
                self.all.push(p);
                self.all.len() - 1
            })
    }
}

/// The normals are not written: they follow from the corners. A mesh whose
/// normals are others is not kept.
pub fn write(w: &mut Writer, m: &Mesh) {
    write_corners(w, m);
    let own = |t: &Tri| (t.p[1] - t.p[0]).cross(t.p[2] - t.p[0]).normalize_or_zero();
    if m.tris.iter().any(|t| own(t) != t.normal) {
        w.spoil();
    }
}

/// [`write`] for a mesh whose normals are nearly those of its corners, such
/// as one moved to another place: they come back as the corners say.
pub fn write_corners(w: &mut Writer, m: &Mesh) {
    let mut points = Points::default();
    let tris: Vec<[usize; 3]> = m.tris.iter().map(|t| t.p.map(|p| points.put(p))).collect();
    let edges: Vec<[usize; 2]> = m.edges.iter().map(|e| e.map(|p| points.put(p))).collect();
    w.index(points.all.len());
    points.all.iter().for_each(|p| w.vec3(*p));
    w.index(tris.len());
    for (t, corners) in m.tris.iter().zip(tris) {
        w.index(t.face as usize);
        corners.iter().for_each(|c| w.index(*c));
    }
    w.index(edges.len());
    for (k, ends) in edges.into_iter().enumerate() {
        ends.iter().for_each(|c| w.index(*c));
        match m.edge_of.get(k) {
            Some(e) => w.index(*e as usize),
            None => w.spoil(),
        }
    }
}

/// The mesh of a body with `faces` faces and `edges` edges.
pub fn read(r: &mut Reader, faces: usize, edges: usize) -> Result<Mesh, Damaged> {
    let points = r.list(24, Reader::vec3)?;
    let n = points.len();
    let mut m = Mesh::default();
    let count = r.count(4)?;
    m.tris.reserve(count);
    for _ in 0..count {
        let face = r.index(faces)? as u32;
        let (a, b, c) = (r.index(n)?, r.index(n)?, r.index(n)?);
        m.push_tri(points[a], points[b], points[c], face);
    }
    let count = r.count(3)?;
    for _ in 0..count {
        m.edges.push([points[r.index(n)?], points[r.index(n)?]]);
        m.edge_of.push(r.index(edges)? as u32);
    }
    Ok(m)
}
