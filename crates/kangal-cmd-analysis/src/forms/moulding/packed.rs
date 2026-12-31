// SPDX-License-Identifier: AGPL-3.0-or-later
//! Packing, cooling and warping of a part that is full
//! (docs/design/moulding.md, "Packing and cooling", "Warping").

use super::{failed, why, Asked};
use crate::engines::{elastic, BodyOf, Job};
use crate::material::Material;
use kangal_analysis::structure::{compute_structure_on, Body, Floating, Load, Structure};
use kangal_analysis::{AnalysisError, MeshSpec, Meshed, Watch};
use kangal_mould::{pack, Cavity, Filling, Melt, Packed, Packing, Process, Volume, Warped};
use std::sync::Arc;

/// What came after the filling, as far as it could be worked out.
#[derive(Default)]
pub(super) struct After {
    pub(super) packed: Option<Packed>,
    /// Of each body; none: not worked out.
    pub(super) warped: Vec<Warped>,
    /// Why something is missing.
    pub(super) missing: Vec<String>,
}

fn volume_of(job: &Job, m: &Material) -> Result<Volume, AnalysisError> {
    let v = m.full_data().melt_volume_at(job.kelvin());
    let v = v.map_err(|e| why(format!("{}: {e}", m.name)))?;
    Ok(Volume {
        melt: v.melt,
        solid: v.solid,
        turns: v.turns,
        crystals: v.crystals,
    })
}

/// Packs and cools the part. A plastic without its volume over pressure, or a
/// part that is not full, is no error: the filling still says something.
#[allow(clippy::too_many_arguments)]
pub(super) fn after(
    job: &Job,
    asked: &Asked,
    bodies: &[BodyOf],
    m: &Material,
    meshed: &[&Meshed],
    (cavity, melt, process, filling): (&Cavity, &Melt, &Process, &Filling),
    told: &mut dyn FnMut(f64),
    watch: &mut Watch,
) -> Result<After, AnalysisError> {
    let mut out = After::default();
    let Some(own) = &asked.packs else {
        return Ok(out);
    };
    if !filling.is_full() {
        return Ok(out);
    }
    let volume = match volume_of(job, m) {
        Ok(v) => v,
        Err(e) => {
            out.missing.push(format!("Packing was not computed. {e}"));
            return Ok(out);
        }
    };
    let packing = Packing {
        course: vec![[0.0, own.pressure], [own.time, own.pressure]],
        ejects: own.ejects,
        room: own.room,
    };
    let ask = watch.stopped;
    let stopped = || ask();
    let packed = pack(
        cavity, melt, &volume, process, &packing, filling, told, &stopped,
    )
    .map_err(failed)?;
    if own.warps {
        // Runners are cut off: they warp by themselves.
        let strain = super::outcome::to_all(meshed, &packed.shrinks);
        let mut each = || -> Result<Vec<Warped>, AnalysisError> {
            let mut all = Vec::new();
            for ((body, own), at) in bodies.iter().zip(meshed).zip(&cavity.bodies) {
                all.push(warped(body, m, own, &strain[at.clone()], watch)?);
            }
            Ok(all)
        };
        match each() {
            Ok(w) => out.warped = w,
            Err(AnalysisError::Stopped) => return Err(AnalysisError::Stopped),
            Err(e) => out.missing.push(format!("Warping was not computed: {e}")),
        }
    }
    out.packed = Some(packed);
    Ok(out)
}

/// The free part with the strain of each place: a third of what its volume
/// shrank.
fn warped(
    body: &BodyOf,
    m: &Material,
    meshed: &Meshed,
    shrinks: &[f64],
    watch: &mut Watch,
) -> Result<Warped, AnalysisError> {
    let strain = shrinks.iter().map(|s| -s / 3.0).collect();
    let structure = Structure {
        bodies: vec![Body {
            name: body.name.to_owned(),
            solid: &body.solid.solid,
            material: elastic(m),
            by_place: None,
            density: Some(m.density),
            expansion: None,
            mesh: MeshSpec::of_size(1.0),
        }],
        floating: Floating::Inertia,
        ..Structure::default()
    };
    let loads = [Load::Warmed {
        strain: Arc::new(vec![strain]),
    }];
    let found = compute_structure_on(&structure, &[meshed], &loads, watch)?;
    Ok(Warped::of(&found.field.nodes, &found.field.displacement))
}
