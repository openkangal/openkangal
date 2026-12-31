// SPDX-License-Identifier: AGPL-3.0-or-later
//! From densities to the body as the part will have it, and what is to be
//! said of it.

use crate::analysis::{FormValues, Weight};
use crate::analysis_fields::Skin;
use crate::forms::on_voxels::{of_elastic, of_space, refuse};
use crate::implicit::{grid_leaf_name, StoredGrid};
use kangal_analysis::AnalysisError;
use kangal_generate::{
    filled, recheck, surface, BodySpec, FillError, Rechecked, SpaceError, Surface,
};
use kangal_implicit::{BrepDistance, Graph, GridLeaf, Mesh, MeshSpec, Tape};
use kangal_topology::{Cell, Outcome, Problem, Remark};
use kangal_voxel::Dense;
use std::sync::Arc;

/// Softer than the densities by more than this part is reported.
const SOFTENED: f64 = 0.1;

pub(in crate::forms) struct Finished {
    surface: Surface,
    pub(in crate::forms) mesh: Mesh,
    /// How full each voxel is.
    pub(in crate::forms) filled: Dense<f32>,
    /// The filled volume, mm³.
    pub(in crate::forms) volume: f64,
    pub(in crate::forms) seen: Rechecked,
}

fn surface_of(problem: &Problem, done: &Outcome, smooth: f64) -> Result<Surface, AnalysisError> {
    let cells = problem.cells.iter();
    let space: Vec<bool> = cells.clone().map(|c| *c != Cell::Empty).collect();
    let kept = cells.enumerate().filter(|(_, c)| **c == Cell::Kept);
    let kept: Vec<usize> = kept.map(|(e, _)| e).collect();
    let spec = BodySpec {
        smooth,
        ..BodySpec::default()
    };
    surface(&done.density, &space, &kept, &spec).map_err(|e| refuse(e.to_string()))
}

impl Finished {
    /// The surface cut by the exact faces of `solid`, as the part will have
    /// it, computed once more.
    pub(in crate::forms) fn of(
        problem: &Problem,
        done: &Outcome,
        smooth: f64,
        solid: Arc<BrepDistance>,
        stopped: &(dyn Fn() -> bool + Sync),
    ) -> Result<Finished, AnalysisError> {
        let surface = surface_of(problem, done, smooth)?;
        let (lo, hi) = solid.solid_distance().bounds();
        let frame = *done.density.frame();
        let mut graph = Graph::new();
        let grown = GridLeaf::distance(grid_leaf_name(0), surface.distance.clone());
        let (grown, space) = (graph.leaf(Arc::new(grown)), graph.leaf(solid));
        let failed = |e: String| refuse(format!("the body could not be made: {e}"));
        let root = graph.intersection(grown, space);
        let root = root.map_err(|e| failed(e.to_string()))?;
        let tape = Tape::new(&graph, root).map_err(|e| failed(e.to_string()))?;
        let margin = glam::DVec3::splat(frame.cell);
        let spec = MeshSpec::new(lo - margin, hi + margin, frame.cell);
        let mesh = kangal_implicit::mesh(&tape, &spec).map_err(|e| failed(e.to_string()))?;
        let full = filled(&tape, frame, stopped).map_err(|e| match e {
            FillError::Stopped => AnalysisError::Stopped,
            FillError::Frame(e) => of_space(SpaceError::Frame(e)),
        })?;
        let seen = recheck(problem, done, &full, stopped).map_err(of_elastic)?;
        let volume = full.values().iter().map(|f| f64::from(*f)).sum::<f64>() * frame.cell_volume();
        Ok(Finished {
            surface,
            mesh: mesh.0,
            filled: full,
            volume,
            seen,
        })
    }

    /// What speaks against it, for whatever it was wanted.
    pub(in crate::forms) fn verdict(
        &self,
        mut out: FormValues,
        problem: &Problem,
        done: &Outcome,
    ) -> FormValues {
        let mut say = |weight, text: String| out = std::mem::take(&mut out).say(weight, text);
        for r in &done.quality(problem).remarks() {
            // Loose pieces are gone from the body.
            if *r != Remark::Loose {
                let mut text = r.text().to_owned();
                text[..1].make_ascii_uppercase();
                // Less may be best; nothing is wrong with it.
                let weight = match r {
                    Remark::Spared => Weight::Note,
                    _ => Weight::Warning,
                };
                say(weight, text + ".");
            }
        }
        let softened = self.seen.softer();
        if softened > SOFTENED {
            say(
                Weight::Warning,
                format!(
                    "Smoothing made the body {:.0} % worse than the voxels: smooth less, or use \
                     smaller voxels.",
                    100.0 * softened
                ),
            );
        }
        if self.seen.pieces > 1 {
            let text = format!("The body is in {} pieces.", self.seen.pieces);
            say(Weight::Warning, text);
        }
        let (pieces, voxels) = self.surface.dropped;
        if pieces > 0 {
            let text = format!("{pieces} loose pieces of {voxels} voxels in all were left out.");
            say(Weight::Note, text);
        }
        out
    }

    /// The surface for the part, kept with the numbers.
    pub(in crate::forms) fn kept(&self, out: FormValues) -> FormValues {
        match StoredGrid::distance(&self.surface.distance) {
            Ok(grid) => out.with_body(grid),
            Err(e) => out.say(
                Weight::Warning,
                format!("The body is too large to go into the part: {e}."),
            ),
        }
    }
}

/// The outside of the body for its picture.
pub(in crate::forms) fn skin(mesh: Mesh) -> Arc<Skin> {
    Arc::new(Skin {
        nodes: mesh.positions,
        triangles: mesh.triangles,
        parabolic: false,
        faces: Vec::new(),
    })
}
