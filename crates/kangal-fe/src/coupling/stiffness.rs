// SPDX-License-Identifier: AGPL-3.0-or-later
//! The stiffness of a model: the elements of all bodies, their beds, the
//! bolts, the springs between points, and the weak springs of bodies that
//! nothing holds for certain. Design: `docs/design/mesh-connections.md`.

use super::assemble::Layout;
use super::beam::Beam;
use super::error::CouplingError;
use super::model::{Body, Model};
use crate::assembly::{self, Graph};
use crate::elements::solids;
use crate::FeError;
use kangal_field::Mesh;
use kangal_linsolve::{BlockCsr, Coo, Csr};
use std::collections::BTreeMap;

/// The weak springs of a floating body together, as a part of its Young's
/// modulus times its size: about the part of the load they take away.
const WEAK: f64 = 1e-7;

impl Model {
    pub(super) fn stiffness(
        &self,
        layout: &Layout,
        meshes: &[Mesh],
        beams: &[Beam],
        stopped: &dyn Fn() -> bool,
    ) -> Result<Csr, CouplingError> {
        let n = layout.freedoms();
        let mut out = Csr {
            nrows: n,
            ncols: n,
            indptr: vec![0],
            indices: Vec::new(),
            vals: Vec::new(),
        };
        for ((body, mesh), &first) in self.bodies.iter().zip(meshes).zip(&layout.first_node) {
            let own = elements(body, mesh, stopped).map_err(|error| refused(body, error))?;
            append(&mut out, &own, first);
        }
        out.indptr.resize(n + 1, out.indices.len());
        let mut more = Coo::new(n, n);
        for ((body, mesh), &first) in self.bodies.iter().zip(meshes).zip(&layout.first_node) {
            (body.beds.check_nodes(mesh.nodes.len()))
                .map_err(|_| refused(body, FeError::BadReference))?;
            body.beds.add_at(first as u32, &mut more);
            if body.floats {
                let each = weak_spring(body, mesh);
                (3 * first..3 * (first + mesh.nodes.len())).for_each(|i| more.push(i, i, each));
            }
        }
        self.add_bolts(layout, beams, &mut more);
        self.add_springs(layout, &mut more)?;
        self.add_point_joints(layout, &mut more)?;
        Ok(out.sum(&more.to_csr()))
    }

    fn add_bolts(&self, layout: &Layout, beams: &[Beam], out: &mut Coo) {
        for (bolt, beam) in self.bolts.iter().zip(beams) {
            let at = |i: usize| layout.of_point(bolt.ends[i / 6]) + i % 6;
            for (i, row) in beam.stiffness().iter().enumerate() {
                for (j, &v) in row.iter().enumerate() {
                    if v != 0.0 {
                        out.push(at(i), at(j), v);
                    }
                }
            }
        }
    }

    fn add_springs(&self, layout: &Layout, out: &mut Coo) -> Result<(), CouplingError> {
        for s in &self.springs {
            let known = |p: usize| p < self.points.len();
            let usable = s.stiffness.iter().all(|k| *k >= 0.0 && k.is_finite());
            if !usable || !known(s.from) || !s.to.is_none_or(known) {
                return Err(CouplingError::BadReference(s.name.clone()));
            }
            for (k, &v) in s.stiffness.iter().enumerate().filter(|k| *k.1 > 0.0) {
                let a = layout.of_point(s.from) + k;
                out.push(a, a, v);
                if let Some(b) = s.to.map(|to| layout.of_point(to) + k) {
                    out.push(b, b, v);
                    out.push(a, b, -v);
                    out.push(b, a, -v);
                }
            }
        }
        Ok(())
    }
}

fn refused(body: &Body, error: FeError) -> CouplingError {
    match error {
        FeError::Solve(e) => CouplingError::Solve(e),
        error => CouplingError::Engine {
            body: body.name.clone(),
            error,
        },
    }
}

fn elements(body: &Body, mesh: &Mesh, stopped: &dyn Fn() -> bool) -> Result<BlockCsr, FeError> {
    solids(mesh)?;
    let laws = body.problem.laws(mesh)?;
    assembly::stiffness(mesh, &laws, &BTreeMap::new(), &Graph::of(mesh)?, stopped)
}

/// Adds the rows of the nodes of one body, the first one `first`.
fn append(out: &mut Csr, own: &BlockCsr, first: usize) {
    for r in 0..own.rows() {
        for i in 0..3 {
            for k in own.indptr[r]..own.indptr[r + 1] {
                let c = 3 * (first as u32 + own.indices[k]);
                for j in 0..3 {
                    out.indices.push(c + j as u32);
                    out.vals.push(own.vals[k][3 * i + j]);
                }
            }
            out.indptr.push(out.indices.len());
        }
    }
}

/// The weak spring at each freedom of a floating body.
pub(crate) fn weak_spring(body: &Body, mesh: &Mesh) -> f64 {
    let along = |k: usize| {
        let (lo, hi) = (mesh.nodes.iter().map(|p| p[k]))
            .fold((f64::MAX, f64::MIN), |(l, h), x| (l.min(x), h.max(x)));
        hi - lo
    };
    let size = (0..3).map(along).fold(0.0, f64::max);
    WEAK * body.problem.material.e * size / mesh.nodes.len().max(1) as f64
}
