// SPDX-License-Identifier: AGPL-3.0-or-later
//! From an expression to a checked mesh body, as the part features use it:
//! mesh ([`crate::contour`]), part what only touches
//! ([`crate::make_manifold`]), take out what writing would break
//! ([`crate::finish`]), check the topology of the mesh as written and
//! measure how far the triangles lie from the surface.

use crate::body::{MeshBody, Topology, FOLD_COS};
use crate::clean::{finish, separation, Cleanup};
use crate::contour::{contour, ContourSpec, ContourStats};
use crate::fold::{fix_folds, FoldFix};
use crate::refine::{refine, Refined};
use crate::repair::{make_manifold, Repair};
use glam::DVec3;
use kangal_implicit::{Limits, MeshError, Tape};

/// Preview (Surface Nets) or export (dual contouring) quality.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quality {
    Preview,
    Export,
}

/// A mesh made from an expression, with what was measured on it.
#[derive(Clone, Debug, Default)]
pub struct Converted {
    pub mesh: MeshBody,
    pub stats: ContourStats,
    /// The topology of the mesh as written ([`MeshBody::written`]): what
    /// a reader of the exported file finds.
    pub topology: Topology,
    pub repair: Repair,
    pub cleanup: Cleanup,
    /// What taking the folds out took ([`fix_folds`] after [`finish`],
    /// a few rounds).
    pub refolded: FoldFix,
    /// The cell size used.
    pub cell: f64,
    /// The largest first-order distance `|f| / |∇f|` measured at the
    /// vertices and at every triangle's centre: how far the mesh is from
    /// the surface. For a field (a TPMS) it is an estimate.
    pub deviation: f64,
    /// The edges split to keep the triangles near the surface.
    pub refined: Refined,
    /// Triangle pairs folded back onto each other in the finished mesh
    /// ([`MeshBody::folds`] at [`FOLD_COS`]): none expected at export
    /// quality (a preview is not fixed).
    pub folds: usize,
}

/// Rounds of fixing folds and cleaning up after, at export quality.
const FOLD_ROUNDS: usize = 4;

/// The distance from the surface, as a share of the cell, past which a
/// triangle of an export is split ([`refine`]): under half a cell, the
/// tolerance the features mesh at.
pub const REFINE_WITHIN: f64 = 0.45;

/// The most rounds of splitting.
const REFINE_ROUNDS: usize = 4;

/// Meshes `tape` over the box `[lo, hi]` (grown by two cells, so the shape
/// is not cut at a box it fits in) with cells of `cell`.
pub fn convert(
    tape: &Tape,
    lo: DVec3,
    hi: DVec3,
    cell: f64,
    quality: Quality,
    limits: Limits,
) -> Result<Converted, MeshError> {
    if !(cell.is_finite() && cell > 0.0) {
        return Err(MeshError::BadValue("cell size"));
    }
    let pad = DVec3::splat(2.0 * cell);
    let (lo, hi) = (lo - pad, hi + pad);
    let spec = match quality {
        Quality::Preview => ContourSpec::preview(lo, hi, cell),
        Quality::Export => ContourSpec::export(lo, hi, cell),
    }
    .with_limits(limits);
    let (mut mesh, stats) = contour(tape, &spec)?;
    let repair = make_manifold(&mut mesh);
    let eps = separation(&mesh, cell);
    let mut cleanup = finish(&mut mesh, eps);
    let clipped = tape.clipped(lo, hi);
    let mut refolded = FoldFix::default();
    let fold_rounds = match quality {
        Quality::Export => FOLD_ROUNDS,
        Quality::Preview => 0,
    };
    for round in 0..fold_rounds {
        let r = fix_folds(&mut mesh, None, &clipped, cell);
        if round == 0 {
            refolded.found = r.found;
        }
        refolded.flipped += r.flipped;
        refolded.moved += r.moved;
        refolded.collapsed += r.collapsed;
        refolded.untangled += r.untangled;
        refolded.left = r.left;
        if r.flipped + r.moved + r.collapsed + r.untangled == 0 {
            break;
        }
        // The cleanup again on what the fixing left (slivers of a moved
        // vertex), then the folds that leaves.
        cleanup.add(&finish(&mut mesh, eps));
    }
    // At export quality no triangle is left farther than the tolerance the
    // features mesh at (half a cell) where splitting can help; the
    // distance is measured at every triangle either way.
    let rounds = match quality {
        Quality::Export => REFINE_ROUNDS,
        Quality::Preview => 0,
    };
    let refined = refine(&mut mesh, &clipped, REFINE_WITHIN * cell, eps, rounds);
    let topology = mesh.written().topology();
    let deviation = refined.deviation.max(stats.max_vertex_error);
    let folds = mesh.folds(FOLD_COS).len();
    Ok(Converted {
        mesh,
        stats,
        topology,
        repair,
        cleanup,
        refolded,
        refined,
        cell,
        deviation,
        folds,
    })
}
