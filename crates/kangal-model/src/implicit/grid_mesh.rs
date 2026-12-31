// SPDX-License-Identifier: AGPL-3.0-or-later
//! A mesh as the input of a Voxel Grid (docs/design/voxel-grid.md, *From a
//! mesh*): an imported one, such as a scan, or one made in the part.

use super::grids::voxel::{scan, Sparse};
use super::{made_of, raw, ImplicitBody, Made};
use crate::body::Failure;
use crate::build::Build;
use crate::doc::{Document, FeatureId, FeatureKind};
use crate::import::mesh::MeshData;
use crate::shared::Shared;
use glam::DVec3;
pub use scan::Report;
use std::sync::Arc;

/// The largest hole that is closed, mm; 0 or absent: all.
pub const HOLES: &str = "Holes";
/// Pieces with less of the area of the largest, percent, are left out.
pub const PIECES: &str = "Pieces";
/// The [`PIECES`] of a feature that has none.
pub const USUAL_PIECES: f64 = 2.0;

/// Triangles of the part, held by what they came from, so that the same
/// ones are known again.
#[derive(Clone)]
pub struct MeshInput(Held);

#[derive(Clone)]
enum Held {
    /// Imported: with the length of its unit in mm.
    Own(Shared<MeshData>, f64),
    Made(Arc<Made>),
}

impl MeshInput {
    /// The mesh `id` is, if that is all it is.
    pub fn of(doc: &Document, out: &Build, id: FeatureId) -> Option<MeshInput> {
        if let Some(FeatureKind::Mesh(m)) = doc.feature(id).map(|f| &f.kind) {
            return Some(MeshInput(Held::Own(m.mesh.clone(), m.scale())));
        }
        let made = made_of(out, id)?;
        let conversion = matches!(
            doc.feature(id).map(|f| &f.kind),
            Some(FeatureKind::MeshConversion(_))
        );
        (conversion || made.mesh_only).then_some(MeshInput(Held::Made(made)))
    }

    /// Is it the same mesh, not only an equal one?
    pub fn same(&self, other: &MeshInput) -> bool {
        match (&self.0, &other.0) {
            (Held::Own(a, s), Held::Own(b, t)) => Shared::ptr_eq(a, b) && s == t,
            (Held::Made(a), Held::Made(b)) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }

    /// Its points in mm and its triangles.
    pub fn parts(&self) -> (Vec<DVec3>, &[[u32; 3]]) {
        match &self.0 {
            Held::Own(m, scale) => (
                m.vertices.iter().map(|p| *p * *scale).collect(),
                &m.triangles,
            ),
            Held::Made(m) => (m.mesh.positions.clone(), &m.mesh.triangles),
        }
    }

    /// A voxel as fine as its triangles, within reason.
    pub fn usual_voxel(&self) -> Option<f64> {
        let (points, triangles) = self.parts();
        scan::usual_voxel(&points, triangles)
    }

    pub(super) fn sample(
        &self,
        data: &ImplicitBody,
        voxel: f64,
        band: f64,
    ) -> Result<(Sparse, Report), Failure> {
        let (points, triangles) = self.parts();
        let options = scan::Options {
            voxel,
            band,
            holes: data.param(HOLES).unwrap_or(0.0).max(0.0),
            pieces: data.param(PIECES).unwrap_or(USUAL_PIECES).clamp(0.0, 100.0) / 100.0,
        };
        let stopped = &kangal_kernel::interrupt::stopped;
        scan::grid_of(&points, triangles, &options, stopped).map_err(|e| match e {
            scan::ScanError::Empty => "err_gt_mesh_empty".into(),
            scan::ScanError::Open { holes, largest } => raw(
                "err_gt_holes",
                format!(
                    "{holes}, the largest {} mm",
                    crate::command::number_text(largest, 1)
                ),
            ),
            scan::ScanError::Grid(e) => super::grids::too_fine(e),
        })
    }
}
