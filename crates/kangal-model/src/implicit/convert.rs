// SPDX-License-Identifier: AGPL-3.0-or-later
//! Convert to Mesh: an implicit body meshed for export, to a tolerance.

use super::{
    draft_note, made_of, mesh_failure, mesh_within, predicted_cells, raw, Made, Param,
    DRAFT_MAX_CELLS, DRAFT_STEPS,
};
use crate::body::Failure;
use crate::build::Build;
use crate::doc::FeatureId;
use kangal_implicit::{Limits, Tape};
use kangal_mesh::Quality;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// How a Convert to Mesh places its vertices.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum MeshMethod {
    /// Dual contouring: sharp edges and corners kept.
    #[default]
    DualContouring,
    /// Surface Nets: smooth, edges rounded by about a cell.
    SurfaceNets,
}

/// Convert to Mesh: an implicit body meshed for export.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MeshConversion {
    /// The implicit feature meshed.
    pub source: Option<FeatureId>,
    /// The largest distance of the triangles from the surface asked for,
    /// mm. The cell size is twice it; the distance measured is reported,
    /// with a warning when it is larger.
    pub tolerance: f64,
    #[serde(default)]
    pub method: MeshMethod,
}

impl Default for MeshConversion {
    fn default() -> Self {
        MeshConversion {
            source: None,
            tolerance: 0.1,
            method: MeshMethod::DualContouring,
        }
    }
}

impl MeshConversion {
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        self.source.iter().copied()
    }

    pub fn references_mut(&mut self) -> impl Iterator<Item = &mut FeatureId> + '_ {
        self.source.iter_mut()
    }
}

type Last = (
    Arc<Made>,
    MeshConversion,
    Result<(Made, Option<Failure>), Failure>,
);

static LAST: std::sync::Mutex<Option<Last>> = std::sync::Mutex::new(None);

pub(super) fn forget() {
    super::last::take(&LAST);
}

/// Updates a Convert to Mesh: the source's expression meshed at export
/// quality. A deviation over the tolerance, or a mesh that is not a closed
/// 2-manifold as written, is a warning (the second value): the mesh is
/// kept.
///
/// The last conversion is remembered with its source's result: the dialog
/// makes it on OK (to refuse a tolerance too fine before the feature is
/// made) and the update that follows takes it from there instead of
/// meshing again.
pub fn convert(out: &Build, data: &MeshConversion) -> Result<(Made, Option<Failure>), Failure> {
    let source = data.source.and_then(|s| made_of(out, s));
    if let Some(src) = &source {
        if let Ok(last) = LAST.lock() {
            if let Some((s, d, r)) = last.as_ref() {
                if Arc::ptr_eq(s, src) && d == data {
                    return r.clone();
                }
            }
        }
    }
    let r = convert_within(out, data, Limits::default().max_cells, 0).map(|(m, n, _)| (m, n));
    // Stopped: no result to keep.
    if kangal_kernel::interrupt::stopped() {
        return r;
    }
    if let (Some(src), Ok(mut last)) = (source, LAST.lock()) {
        *last = Some((src, data.clone(), r.clone()));
    }
    r
}

/// What the Convert to Mesh dialog shows while its values change: the
/// conversion itself when it fits [`DRAFT_MAX_CELLS`], else Surface Nets
/// on a coarser cell with the note `warn_gt_draft`; the third value says
/// whether it is a draft (its readings are not the export's).
pub fn convert_draft(
    out: &Build,
    data: &MeshConversion,
) -> Result<(Made, Option<Failure>, bool), Failure> {
    convert_within(out, data, DRAFT_MAX_CELLS, DRAFT_STEPS)
}

fn convert_within(
    out: &Build,
    data: &MeshConversion,
    max_cells: usize,
    steps: usize,
) -> Result<(Made, Option<Failure>, bool), Failure> {
    let source = data.source.ok_or_else(|| Failure::from("err_gt_missing"))?;
    let made = made_of(out, source).ok_or_else(|| Failure::from("err_gt_not_implicit"))?;
    if made.mesh_only {
        return Err("err_gt_mesh_input".into());
    }
    made.whole()?;
    if !(data.tolerance.is_finite() && data.tolerance > 0.0) {
        return Err("err_gt_tolerance".into());
    }
    let tape = Tape::new(&made.graph, made.root).map_err(|e| raw("err_gt_graph", e.to_string()))?;
    // A draft (a conversion too large for the dialog's budget) is a quick
    // look: Surface Nets whatever the method.
    let full = steps == 0
        || predicted_cells(&tape, made.bounds, 2.0 * data.tolerance) <= 0.7 * max_cells as f64;
    let quality = match data.method {
        MeshMethod::DualContouring if full => Quality::Export,
        _ => Quality::Preview,
    };
    let (c, coarser) = mesh_within(
        &tape,
        made.bounds,
        2.0 * data.tolerance,
        quality,
        max_cells,
        steps,
    )
    .map_err(mesh_failure)?;
    if c.mesh.triangles.is_empty() {
        return Err("err_gt_empty".into());
    }
    let note = if coarser > 0 {
        // A draft's deviation and topology are not the export's.
        Some(draft_note(c.cell))
    } else if !c.topology.is_manifold() {
        Some(raw("warn_gt_not_manifold", c.topology.to_string()))
    } else if c.deviation > data.tolerance {
        Some(raw(
            "warn_gt_tolerance",
            format!("{} mm", crate::command::number_text(c.deviation, 4)),
        ))
    } else {
        None
    };
    Ok((
        Made {
            graph: made.graph.clone(),
            root: made.root,
            bounds: made.bounds,
            mesh: Arc::new(c.mesh),
            topology: c.topology,
            cell: c.cell,
            coarse_for: None,
            deviation: c.deviation,
            params: vec![Param {
                name: "Tolerance".into(),
                value: data.tolerance,
            }],
            warnings: made.warnings.clone(),
            chained: made.chained,
            mesh_only: false,
            sources: made.sources.clone(),
            unbound: false,
        },
        note,
        coarser > 0,
    ))
}
