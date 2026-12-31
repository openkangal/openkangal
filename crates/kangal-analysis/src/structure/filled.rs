// SPDX-License-Identifier: AGPL-3.0-or-later
//! The motions of a structure together with the air or liquid it holds
//! (docs/design/sound.md, "Together with what it holds").

use super::check::{check, density};
use super::linear::{can_open, loaded_error, options, settled, Linear};
use super::modes::prestress;
use super::{turns, Load, Structure, StructureResult};
use crate::compute::start;
use crate::frequency::TONNE_PER_MM3;
use crate::sound::{sides_on, sound_error, space_of, Swung};
use crate::{AnalysisError, Meshed, Stage, Watch, MAX_MODES};
use glam::DVec3;
use kangal_fe::loaded::Swinging;
use kangal_field::ElementSearch;
use kangal_geom::brep::FaceId;
use kangal_sound::together::{common_modes, Common, Filling, Walls, Wet};
use kangal_sound::{Fineness, Medium};

/// What fills it. The faces are those of the solid the fluid was meshed from.
#[derive(Clone, Copy, Debug)]
pub struct Filled<'a> {
    pub meshed: &'a Meshed,
    /// In t/mm³ and mm/s.
    pub medium: Medium,
    /// Where it touches the structure; faces that are neither here nor `free`
    /// are rigid.
    pub wet: &'a [FaceId],
    /// Where it ends at the outside air.
    pub free: &'a [FaceId],
    /// The free faces slosh under this acceleration, mm/s²; `None`: the
    /// pressure on them stays zero.
    pub gravity: Option<f64>,
    /// The two meshes may be so far apart, mm.
    pub reach: f64,
}

#[derive(Clone, Debug)]
pub struct FilledModes {
    pub modes: Vec<FilledMode>,
    /// Of the mesh of the fluid.
    pub fineness: Fineness,
    /// Of the fluid, kg.
    pub mass: f64,
    /// The part of the faces called wet that lies on the structure.
    pub touching: f64,
    pub notes: Vec<String>,
}

/// One motion; its largest displacement is 1.
#[derive(Clone, Debug)]
pub struct FilledMode {
    /// Hz.
    pub frequency: f64,
    /// At the nodes of all bodies.
    pub shape: Vec<DVec3>,
    /// On the nodes of the bodies the fluid touches, the largest size 1; 0 at
    /// all others.
    pub pressure: Vec<f64>,
    /// The part of the elastic energy that is in the bodies, not in the
    /// fluid.
    pub in_part: f64,
    pub remainder: f64,
}

/// The lowest `modes` motions of the held `structure` with what fills it, on
/// the meshes of its bodies. `state`: the loads and the static result it
/// stands under all the time, if any; tension makes it stiffer.
pub fn compute_filled_modes_on(
    structure: &Structure,
    meshed: &[&Meshed],
    filled: &Filled,
    state: Option<(&[Load], &StructureResult)>,
    modes: usize,
    watch: &mut Watch,
) -> Result<FilledModes, AnalysisError> {
    check(structure)?;
    if !(1..=MAX_MODES).contains(&modes) {
        return Err(AnalysisError::BadInput("the number of modes"));
    }
    start(watch, Stage::Solve)?;
    let mut notes = Vec::new();
    let held = if can_open(structure) {
        settled(structure, state.map(|s| s.1), &mut notes)
    } else {
        structure.clone()
    };
    let densities: Vec<f64> = (structure.bodies.iter())
        .map(|b| density(b, "its frequencies").map(|d| d * TONNE_PER_MM3))
        .collect::<Result<_, _>>()?;
    if let Some((loads, _)) = state {
        turns::left_out(loads, &mut notes);
    }
    let stress = state.map(|s| prestress(structure, s)).transpose()?;
    let linear = Linear::new(&held, meshed)?;
    let o = options(&watch.stopped);
    let part = Swinging::new(linear.subject(), &densities, stress.as_deref(), &o);
    let part =
        Swung(part.map_err(|e| loaded_error(e, "it buckles under the loads it stands under"))?);

    let space = space_of(filled.meshed, filled.medium, &watch.stopped)?;
    let sides: Vec<Vec<(u32, u8)>> = (meshed.iter()).map(|m| m.mesh.outer_faces()).collect();
    let walls: Vec<Walls> = (meshed.iter().zip(&sides))
        .map(|(m, faces)| Walls {
            mesh: &m.mesh,
            faces,
        })
        .collect();
    let on = sides_on(filled.meshed, filled.wet);
    let wet = Wet::of(&space, &on, &walls, filled.reach).map_err(sound_error)?;
    let free = sides_on(filled.meshed, filled.free);
    let (open, surface) = match filled.gravity {
        Some(g) if !free.is_empty() => (Vec::new(), Some((&free, g))),
        _ => (space.nodes_on(&free), None),
    };
    let filling = Filling {
        space: &space,
        wet: &wet,
        open: &open,
        surface,
    };
    let found = common_modes(&part, &filling, modes, &watch.stopped).map_err(sound_error)?;
    let near = near_fluid(meshed, &sides, filled)?;
    Ok(FilledModes {
        modes: found.into_iter().map(|m| mode(m, &near)).collect(),
        fineness: space.fineness,
        mass: 1000.0 * space.volume * filled.medium.density,
        touching: wet.touching / wet.area,
        notes,
    })
}

/// For each node of the bodies the nodes of the fluid beside it with their
/// weights; none where the fluid is not near.
type Beside = Vec<Vec<(u32, f64)>>;

fn near_fluid(
    meshed: &[&Meshed],
    sides: &[Vec<(u32, u8)>],
    filled: &Filled,
) -> Result<Beside, AnalysisError> {
    let on = sides_on(filled.meshed, filled.wet);
    let search = ElementSearch::on_faces(&filled.meshed.mesh, &on);
    let search = search.map_err(|_| AnalysisError::BadInput("the mesh of the fluid"))?;
    let mut out = Vec::new();
    for (m, sides) in meshed.iter().zip(sides) {
        let mesh = &m.mesh;
        let mut skin = vec![false; mesh.nodes.len()];
        for (e, side) in sides {
            let nodes = mesh.face_nodes(*e as usize, *side as usize);
            for n in nodes.into_iter().flatten() {
                skin[n as usize] = true;
            }
        }
        out.extend(skin.iter().zip(&mesh.nodes).map(|(on_skin, at)| {
            let place = search.nearest_on_skin(*at).filter(|_| *on_skin);
            let near = place.filter(|p| p.distance <= filled.reach);
            near.map_or_else(Vec::new, |p| search.weights(&p).collect())
        }));
    }
    Ok(out)
}

fn mode(m: Common, near: &Beside) -> FilledMode {
    let shape: Vec<DVec3> = (m.displacement.chunks_exact(3))
        .map(DVec3::from_slice)
        .collect();
    let pressure = near.iter().map(|w| -> f64 {
        let each = w.iter().map(|(n, w)| w * m.pressure[*n as usize]);
        each.sum()
    });
    let pressure: Vec<f64> = pressure.collect();
    let by = |largest: f64| if largest > 0.0 { 1.0 / largest } else { 0.0 };
    let far = by(shape.iter().map(|d| d.length()).fold(0.0, f64::max));
    let high = by(pressure.iter().map(|p| p.abs()).fold(0.0, f64::max));
    FilledMode {
        frequency: m.frequency,
        shape: shape.into_iter().map(|d| d * far).collect(),
        pressure: pressure.into_iter().map(|p| p * high).collect(),
        in_part: m.in_part,
        remainder: m.remainder,
    }
}
