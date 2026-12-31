// SPDX-License-Identifier: AGPL-3.0-or-later
//! The magnetic field as the bodies see it: on their skins and as a whole.

use super::extra::Followed;
use super::magnetic::MagneticCase;
use super::skins::{Means, Skins};
use super::space::Space;
use super::stretch::StretchResult;
use super::windings::Currents;
use crate::structure::BodyRange;
use crate::FieldRounds;
use glam::DVec3;
use kangal_electro::magnetic::{is_beyond_knee, shielding, Law, MagneticModel, Remanence};

/// What a magnetostatic computation says. Flux densities are in V·s/mm²
/// (one is 10⁶ T), fields in A/mm.
#[derive(Clone, Debug, Default)]
pub struct MagneticResult {
    /// The skins of the bodies one after the other, each with nodes of its
    /// own; the triangles of a face stand together.
    pub nodes: Vec<DVec3>,
    pub triangles: Vec<[u32; 3]>,
    /// The face of its body each triangle lies on.
    pub faces: Vec<u32>,
    pub bodies: Vec<BodyRange>,
    /// At the nodes, inside the body.
    pub flux: Vec<DVec3>,
    pub field: Vec<DVec3>,
    /// A/mm², at the nodes; empty without currents.
    pub current: Vec<DVec3>,
    /// What is left of the remanence at the nodes, as a part of it, 1 outside
    /// of the magnets; empty when no magnet can lose any.
    pub left: Vec<f64>,
    /// How many times weaker the field from outside is in what the bodies
    /// close in: in the mean, and at the worst place.
    pub shielded: Option<[f64; 2]>,
    pub windings: Vec<WindingResult>,
    /// H, by rows, in the order of the windings: how the flux through the
    /// turns of one grows with the current of the other, at the currents
    /// there are.
    pub inductance: Vec<Vec<f64>>,
    pub of_bodies: Vec<MagneticBodyResult>,
    /// The strongest flux density in the middle of an element of the room.
    pub around: f64,
    /// J; of a magnet counted from its remanence.
    pub energy: f64,
    pub elements: usize,
    pub mesh_nodes: usize,
    /// What is left of the equations, as a part of what drives the field.
    pub remainder: f64,
    /// Steps until the iron settled.
    pub steps: usize,
    /// Bodies of iron fuller than the last point of their curve somewhere.
    pub beyond: Vec<String>,
    /// Currents that end inside the room.
    pub open_ended: Vec<String>,
    /// What the meshes gave when it was refined.
    pub finer: Option<FieldRounds>,
    /// Of bodies that change their shape in the field.
    pub stretched: Option<StretchResult>,
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct WindingResult {
    pub name: String,
    /// In one turn, A.
    pub current: f64,
    pub turns: f64,
    /// V·s, through all turns.
    pub linkage: f64,
    /// Ω, with steady current.
    pub resistance: Option<f64>,
}

impl WindingResult {
    /// W.
    pub fn loss(&self) -> Option<f64> {
        Some(self.resistance? * self.current * self.current)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct MagneticBodyResult {
    pub name: String,
    /// In the middle of an element.
    pub strongest_flux: f64,
    /// Of a stack: in its steel, when the one above is the mean of steel and
    /// gaps.
    pub in_steel: Option<f64>,
    pub strongest_field: f64,
    pub magnet: Option<MagnetResult>,
    /// N.
    pub force: DVec3,
    /// N·mm, about the origin.
    pub torque: DVec3,
}

/// What works against a magnet.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MagnetResult {
    /// A/mm, the most against its magnetisation.
    pub against: f64,
    /// That over the coercivity, when it is known.
    pub share: Option<f64>,
    /// The part of its volume where the coercivity is reached.
    pub lost: f64,
    /// `None`: its coercivity is not known, so neither is this.
    pub left: Option<MagnetLeft>,
}

/// What a magnet has left of its remanence, as parts of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MagnetLeft {
    pub mean: f64,
    pub lowest: f64,
    /// The part of the volume that is beyond the knee.
    pub beyond: f64,
}

impl MagneticResult {
    /// Anywhere.
    pub fn strongest(&self) -> f64 {
        let all = self.of_bodies.iter().map(|b| b.strongest_flux);
        all.fold(self.around, f64::max)
    }
}

/// Of the body `b`; `None` when it is no magnet.
fn against(
    case: &MagneticCase,
    space: &Space,
    model: &MagneticModel,
    found: &Followed,
    b: usize,
) -> Option<MagnetResult> {
    let kept = &model.materials[b + 1].remanence;
    if *kept == Remanence::None {
        return None;
    }
    let state = &found.state;
    let limit = case.bodies[b].coercivity;
    let mut left = MagnetLeft {
        mean: 0.0,
        lowest: 1.0,
        beyond: 0.0,
    };
    let mut out = MagnetResult::default();
    let mut volume = 0.0;
    let own = (0..space.mesh.tets.len()).filter(|t| space.mesh.region[*t] as usize == b + 1);
    for t in own {
        let way = DVec3::from(kept.at(space.mesh.centre(t))).normalize_or_zero();
        let against = -DVec3::from(state.field[t]).dot(way);
        out.against = out.against.max(against);
        volume += space.mesh.volume(t);
        let share = found.shares[t];
        left.mean += space.mesh.volume(t) * share;
        left.lowest = left.lowest.min(share);
        if is_beyond_knee(share) {
            left.beyond += space.mesh.volume(t);
        }
        if limit.is_some_and(|l| against >= l) {
            out.lost += space.mesh.volume(t);
        }
    }
    out.lost /= volume;
    left.mean /= volume;
    left.beyond /= volume;
    out.left = matches!(model.materials[b + 1].law, Law::Magnet(_)).then_some(left);
    out.share = limit.map(|l| out.against / l);
    Some(out)
}

pub(super) fn magnetic_result(
    case: &MagneticCase,
    space: &Space,
    model: &MagneticModel,
    currents: &Currents,
    found: &Followed,
) -> MagneticResult {
    let state = &found.state;
    let regions = case.bodies.len() + 1;
    let mut strongest = vec![[0.0f64; 2]; regions];
    for ((b, h), r) in state.flux.iter().zip(&state.field).zip(&space.mesh.region) {
        let most = &mut strongest[*r as usize];
        most[0] = most[0].max(DVec3::from(*b).length());
        most[1] = most[1].max(DVec3::from(*h).length());
    }
    let in_steel = |b: usize| {
        let law = &model.materials[b + 1].law;
        let own = state.flux.iter().zip(&space.mesh.region);
        let own = own.filter(|(_, r)| **r as usize == b + 1);
        let size = |f: &[f64; 3]| DVec3::from(law.in_steel(*f)).length();
        matches!(law, Law::Stack(_))
            .then(|| own.map(|(f, _)| size(f)).fold(0.0, kangal_field::larger))
    };
    let windings = currents.windings.iter().zip(&currents.resistance);
    let windings = windings.zip(&state.linkages);
    let mut out = MagneticResult {
        windings: windings
            .map(|((w, resistance), linkage)| WindingResult {
                name: w.name.clone(),
                current: w.current,
                turns: w.turns,
                linkage: *linkage,
                resistance: *resistance,
            })
            .collect(),
        inductance: state.inductance.clone(),
        of_bodies: (case.bodies.iter().enumerate())
            .map(|(b, body)| MagneticBodyResult {
                name: body.name.clone(),
                strongest_flux: strongest[b + 1][0],
                in_steel: in_steel(b),
                strongest_field: strongest[b + 1][1],
                magnet: against(case, space, model, found, b),
                force: state.forces[b + 1].force.into(),
                torque: state.forces[b + 1].torque.into(),
            })
            .collect(),
        shielded: shielding(model, state, case.extra.outer.to_array()),
        around: strongest[0][0],
        energy: state.energy,
        elements: space.mesh.tets.len(),
        mesh_nodes: space.mesh.nodes.len(),
        remainder: state.remainder,
        steps: state.steps,
        beyond: (state.beyond.iter())
            .map(|r| case.bodies[*r as usize - 1].name.clone())
            .collect(),
        open_ended: state.closed.clone(),
        notes: space.notes.clone(),
        ..MagneticResult::default()
    };
    let density = currents.density(space.mesh.tets.len());
    let each = |at: &dyn Fn(usize, usize) -> [f64; 3]| -> Vec<Means> {
        (0..regions)
            .map(|r| Means::of(space, r as u32, at))
            .collect()
    };
    let flux = each(&|t, k| state.corner_flux[t][k]);
    let field = each(&|t, _| state.field[t]);
    let current = each(&|t, _| density[t].to_array());
    let has_knee = model
        .materials
        .iter()
        .any(|m| matches!(m.law, Law::Magnet(_)));
    let left = has_knee.then(|| each(&|t, _| [found.shares[t], 0.0, 0.0]));
    let skins = Skins::of(space);
    let bring = |means: &[Means]| -> Vec<DVec3> {
        let at = |(v, region): &(usize, usize)| means[*region].at(*v).unwrap_or_default();
        skins.of.iter().map(at).collect()
    };
    (out.flux, out.field) = (bring(&flux), bring(&field));
    if let Some(left) = &left {
        let at = |(v, region): &(usize, usize)| left[*region].at(*v).map_or(1.0, |s| s.x);
        out.left = skins.of.iter().map(at).collect();
    }
    if !currents.windings.is_empty() {
        out.current = bring(&current);
    }
    (out.nodes, out.triangles) = (skins.nodes, skins.triangles);
    (out.faces, out.bodies) = (skins.faces, skins.bodies);
    out
}
