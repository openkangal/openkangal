// SPDX-License-Identifier: AGPL-3.0-or-later
//! The pictures: the walls with their pressure, the room for cuts through it, and the surface
//! as triangles of its own behind those of the walls. There are as many of these as the
//! largest surface has; one that is not needed at a moment is a point without a value.

use crate::analysis::{FieldForm, FieldValues, HIGHEST_PRESSURE, SURFACE_SPEED};
use crate::analysis_fields::{Fields, Skin, Step};
use crate::engines::flow_step;
use crate::forms::particles::{M, PA};
use glam::DVec3;
use kangal_analysis::flow::FreeOutcome;
use std::sync::Arc;

/// So many places over all moments together are kept at most.
const MOST_PLACES: usize = 4_000_000;

fn field(form: &'static FieldForm, own: impl Iterator<Item = f64>, count: usize) -> FieldValues {
    let mut sizes: Vec<f64> = own.collect();
    sizes.resize(count, f64::NAN);
    FieldValues::plain(form, sizes)
}

/// The fields of all moments, the last with what the walls bore at the hardest one.
pub(super) fn fields(mut out: FreeOutcome, notes: &mut Vec<String>) -> Fields {
    let of_walls = out.skins.nodes.len();
    let most = out.moments.iter().map(|m| m.surface.len()).max();
    let most = most.unwrap_or(0);
    let all = of_walls + 3 * most;
    let every = (all * out.moments.len()).div_ceil(MOST_PLACES).max(1);
    if every > 1 {
        let last = out.moments.len() - 1;
        let mut k = 0;
        out.moments.retain(|_| {
            k += 1;
            (last + 1 - k) % every == 0
        });
        notes.push(format!(
            "the pictures show one of {every} moments: the surface has many pieces"
        ));
    }
    // Where a piece rests that is not there.
    let rest = out.skins.nodes.first().copied().unwrap_or(DVec3::ZERO);
    let mut skin = Skin {
        nodes: out.skins.nodes.clone(),
        triangles: out.skins.triangles.clone(),
        parabolic: false,
        faces: out.skins.faces.clone(),
    };
    skin.nodes.resize(all, rest);
    let own = (0..most as u32).map(|t| [0, 1, 2].map(|k| of_walls as u32 + 3 * t + k));
    skin.triangles.extend(own);
    // They lie on no face.
    skin.faces.resize(skin.triangles.len(), u32::MAX);
    let count = out.moments.len();
    let mut steps = Vec::with_capacity(count);
    for m in out.moments {
        let mut step = flow_step(&out.skins, m.seen.on_skin, m.seen.room, m.at);
        step.pressure.resize(all, f64::NAN);
        step.shear.resize(all, DVec3::NAN);
        let places = m.surface.iter().flat_map(|(t, _)| t).map(|p| *p - rest);
        step.displacement = vec![DVec3::ZERO; of_walls];
        step.displacement.extend(places);
        step.displacement.resize(all, DVec3::ZERO);
        let speeds = (0..of_walls).map(|_| f64::NAN);
        let speeds = speeds.chain(m.surface.iter().flat_map(|(_, v)| [v / M; 3]));
        step.forms = vec![
            field(&SURFACE_SPEED, speeds, all),
            field(&HIGHEST_PRESSURE, out.hardest.iter().map(|p| p / PA), all),
        ];
        steps.push(step);
    }
    if let Some(Step { walls, .. }) = steps.last_mut() {
        *walls = Some(Arc::new(out.strongest.1));
    }
    Fields {
        skin: Arc::new(skin),
        steps,
    }
}
