// SPDX-License-Identifier: AGPL-3.0-or-later
//! An alternating field as the bodies see it: on their skins at some angles
//! of the swing, and as a whole.

use super::alternating::{AlternatingCase, Driven};
use super::chopped::WaveHeat;
use super::circuits::CircuitResult;
use super::faces::SkinRuleResult;
use super::losses::KeptLosses;
use super::magnetic::MagneticBody;
use super::over_frequency::AtFrequency;
use super::skins::{Means, Skins};
use super::space::Space;
use super::wires::still_thin;
use crate::structure::BodyRange;
use crate::FieldRounds;
use glam::DVec3;
use kangal_electro::magnetic::{
    peak, skin_depth, skins, AlternatingModel, AlternatingState, Phasor,
};
use std::f64::consts::{SQRT_2, TAU};

/// What a computation at one frequency says. Flux densities are in V·s/mm²
/// (one is 10⁶ T), currents and voltages effective ones.
#[derive(Clone, Debug, Default)]
pub struct AlternatingResult {
    /// The skins of the bodies one after the other, each with nodes of its
    /// own; the triangles of a face stand together.
    pub nodes: Vec<DVec3>,
    pub triangles: Vec<[u32; 3]>,
    /// The face of its body each triangle lies on.
    pub faces: Vec<u32>,
    pub bodies: Vec<BodyRange>,
    /// In degrees, from the peak of a current that runs ahead of nothing on.
    pub angles: Vec<f64>,
    /// At each angle, at the nodes, inside the body.
    pub flux: Vec<Vec<DVec3>>,
    /// A/mm².
    pub current: Vec<Vec<DVec3>>,
    /// W/mm³ at the nodes, the mean over time.
    pub heat: Vec<f64>,
    pub windings: Vec<AlternatingWinding>,
    /// Ω by rows, `[in step, a quarter ahead]`: the voltage at one winding
    /// for 1 A in the other. With the resistance of the wire.
    pub impedance: Vec<Vec<[f64; 2]>>,
    pub of_bodies: Vec<AlternatingBodyResult>,
    /// The highest flux density in the middle of an element of the room.
    pub around: f64,
    /// J, the mean over time in the room.
    pub energy: f64,
    /// For a study of heat; not what sheets or wires have no values for.
    pub losses: KeptLosses,
    pub frequency: f64,
    pub elements: usize,
    pub mesh_nodes: usize,
    /// Rounds until the iron settled.
    pub rounds: usize,
    /// How far the heat and what the currents put in are apart, as a part.
    pub balance: f64,
    /// At the frequencies of the curve.
    pub over: Vec<AtFrequency>,
    /// Currents that end inside the room.
    pub open_ended: Vec<String>,
    /// What the meshes gave when it was refined.
    pub finer: Option<FieldRounds>,
    pub notes: Vec<String>,
    pub circuits: Vec<CircuitResult>,
    /// Of chopped currents: the heat above is that of all their waves, all
    /// else that of the first one.
    pub waves: Vec<WaveHeat>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AlternatingWinding {
    pub name: String,
    /// In one turn, A.
    pub current: f64,
    /// Degrees.
    pub ahead: f64,
    pub turns: f64,
    /// Ω: what one meets here when only this one has a current. `None`: the
    /// resistivity of the wire is not known.
    pub resistance: Option<f64>,
    /// Ω with steady current.
    pub steady: Option<f64>,
    /// H.
    pub inductance: f64,
    /// mm: of a coil whose wire is not told, how thick it may be until it
    /// loses a tenth more than was computed.
    pub still_thin: Option<f64>,
    /// The diameter of a wire that is told over the depth of its skin.
    pub over_skin: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AlternatingBodyResult {
    pub name: String,
    /// The highest at any time, in the middle of an element.
    pub strongest_flux: f64,
    /// W, the mean over time; `None`: a coil whose wire has no resistivity.
    pub loss: Option<f64>,
    pub skin: Option<SkinResult>,
    /// Of a body that goes by its skin.
    pub by_skin: Option<SkinRuleResult>,
    /// N, the mean over time.
    pub force: DVec3,
    /// N·mm, about the origin.
    pub torque: DVec3,
}

/// How the elements follow the skin the current runs in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SkinResult {
    /// mm.
    pub depth: f64,
    /// The size of the elements where the heat is, mm.
    pub size: f64,
    /// The size over the depth.
    pub ratio: f64,
}

impl AlternatingResult {
    /// Anywhere at any time.
    pub fn strongest(&self) -> f64 {
        let all = self.of_bodies.iter().map(|b| b.strongest_flux);
        all.fold(self.around, f64::max)
    }

    /// W of all bodies whose loss is known.
    pub fn loss(&self) -> f64 {
        self.of_bodies.iter().filter_map(|b| b.loss).sum()
    }
}

/// Every 30 degrees of a whole swing.
const ANGLES: usize = 12;

/// W/mm³ in each element, with the wires of the coils.
pub(super) fn heat(space: &Space, named: &[Driven], state: &AlternatingState) -> Vec<f64> {
    let mut out = state.heat.clone();
    let wires = named.iter().filter_map(|d| d.wire);
    for (body, resistivity) in wires.filter_map(|(b, r)| Some((b, r?))) {
        for (t, heat) in out.iter_mut().enumerate() {
            if space.mesh.region[t] as usize == body + 1 {
                let [a, b] = state.current[t].map(DVec3::from);
                *heat += resistivity * (a.length_squared() + b.length_squared());
            }
        }
    }
    out
}

/// W in each region.
pub(super) fn losses(space: &Space, heat: &[f64]) -> Vec<f64> {
    let regions = space.mesh.region.iter().max().map_or(0, |r| *r as usize);
    let mut out = vec![0.0; regions + 1];
    for (t, h) in heat.iter().enumerate() {
        out[space.mesh.region[t] as usize] += h * space.mesh.volume(t);
    }
    out
}

/// The highest flux density at any time in each region.
fn strongest(space: &Space, state: &AlternatingState, regions: usize) -> Vec<f64> {
    let mut out = vec![0.0f64; regions];
    for (b, r) in state.flux.iter().zip(&space.mesh.region) {
        out[*r as usize] = out[*r as usize].max(peak(b));
    }
    out
}

/// What the field does in each body; `losses` by region.
pub(super) fn bodies_of(
    case: &AlternatingCase,
    space: &Space,
    model: &AlternatingModel,
    named: &[Driven],
    state: &AlternatingState,
    losses: &[f64],
) -> Vec<AlternatingBodyResult> {
    let strongest = strongest(space, state, case.field.bodies.len() + 1);
    let unknown = |b: usize| named.iter().any(|d| d.wire == Some((b, None)));
    let skins_of = skins(model, state);
    let one = |(b, body): (usize, &MagneticBody)| {
        let force = &state.forces[b + 1];
        AlternatingBodyResult {
            name: body.name.clone(),
            strongest_flux: strongest[b + 1],
            loss: (!unknown(b)).then_some(losses.get(b + 1).copied().unwrap_or(0.0)),
            skin: skins_of[b + 1].map(|s| SkinResult {
                depth: s.depth,
                size: s.size,
                ratio: s.ratio,
            }),
            by_skin: (state.by_skin.iter())
                .find(|s| s.region as usize == b + 1)
                .map(|s| SkinRuleResult {
                    depth: s.depth,
                    thickness: s.thickness,
                }),
            force: force.force.into(),
            torque: force.torque.into(),
        }
    };
    case.field.bodies.iter().enumerate().map(one).collect()
}

/// The windings, and the voltages at each for 1 A in the others.
pub(super) fn windings(
    case: &AlternatingCase,
    space: &Space,
    named: &[Driven],
    state: &AlternatingState,
) -> (Vec<AlternatingWinding>, Vec<Vec<[f64; 2]>>) {
    let mut impedance: Vec<Vec<[f64; 2]>> = (state.impedance.iter().take(named.len()))
        .map(|row| row.iter().take(named.len()).map(|z| [z.re, z.im]).collect())
        .collect();
    let mut windings = Vec::new();
    for (i, (d, current)) in named.iter().zip(&state.drives).enumerate() {
        let wire = match d.wire {
            Some(_) => d.steady,
            None => Some(0.0),
        };
        impedance[i][i][0] += wire.unwrap_or(0.0);
        let [re, im] = impedance[i][i];
        let conductivity = (d.wire.filter(|_| d.round.is_none()))
            .and_then(|(b, _)| Some(1.0 / case.field.bodies[b].resistivity?));
        windings.push(AlternatingWinding {
            name: d.name.clone(),
            current: current.norm_sqr().sqrt(),
            ahead: current.im.atan2(current.re).to_degrees(),
            turns: d.turns,
            resistance: wire.map(|_| re),
            steady: d.steady,
            inductance: im / (TAU * case.frequency),
            still_thin: conductivity.and_then(|k| still_thin(d, space, state, k, case.frequency)),
            over_skin: wire_over_skin(case, d),
        });
    }
    (windings, impedance)
}

/// The diameter of the wire of `d`, when it is told, over its skin.
fn wire_over_skin(case: &AlternatingCase, d: &Driven) -> Option<f64> {
    let resistivity = case.field.bodies[d.wire?.0].resistivity?;
    Some(d.round?.diameter / skin_depth(case.frequency, 1.0, 1.0 / resistivity))
}

pub(super) fn alternating_result(
    case: &AlternatingCase,
    space: &Space,
    model: &AlternatingModel,
    named: &[Driven],
    state: &AlternatingState,
    heat: &[f64],
) -> AlternatingResult {
    let regions = case.field.bodies.len() + 1;
    let count = space.mesh.tets.len();
    let losses = losses(space, heat);
    let (windings, impedance) = windings(case, space, named, state);
    let elements = (0..count)
        .filter(|t| space.mesh.region[*t] > 0)
        .map(|t| (space.mesh.tets[t], space.mesh.region[t] - 1, heat[t]));
    let mut out = AlternatingResult {
        windings,
        impedance,
        of_bodies: bodies_of(case, space, model, named, state, &losses),
        around: strongest(space, state, regions)[0],
        energy: state.energy,
        losses: KeptLosses::of(&space.mesh.nodes, elements),
        frequency: case.frequency,
        elements: count,
        mesh_nodes: space.mesh.nodes.len(),
        rounds: state.rounds,
        balance: state.balance,
        open_ended: (named.iter().filter(|d| d.open_ended))
            .map(|d| d.name.clone())
            .collect(),
        notes: space.notes.clone(),
        ..AlternatingResult::default()
    };
    let skins = Skins::of(space);
    let each = |at: &dyn Fn(usize, usize) -> [f64; 3]| -> Vec<DVec3> {
        let means: Vec<Means> = (0..regions)
            .map(|r| Means::of(space, r as u32, at))
            .collect();
        let at = |(v, region): &(usize, usize)| means[*region].at(*v).unwrap_or_default();
        skins.of.iter().map(at).collect()
    };
    let parts = |of: &[[Phasor; 4]]| [0, 1].map(|part| each(&|t, k| of[t][k][part]));
    let [flux, current] = [&state.corner_flux, &state.corner_current].map(|of| parts(of));
    for i in 0..ANGLES {
        let angle = 360.0 * i as f64 / ANGLES as f64;
        let (sin, cos) = angle.to_radians().sin_cos();
        let now = |[re, im]: &[Vec<DVec3>; 2]| -> Vec<DVec3> {
            let both = re.iter().zip(im);
            both.map(|(a, b)| SQRT_2 * (*a * cos - *b * sin)).collect()
        };
        out.angles.push(angle);
        out.flux.push(now(&flux));
        out.current.push(now(&current));
    }
    out.heat = each(&|t, _| [heat[t], 0.0, 0.0])
        .iter()
        .map(|v| v.x)
        .collect();
    (out.nodes, out.triangles) = (skins.nodes, skins.triangles);
    (out.faces, out.bodies) = (skins.faces, skins.bodies);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_peak_is_the_long_axis_of_the_ellipse() {
        let one = |a: [f64; 3], b: [f64; 3]| peak(&[a, b]);
        assert!((one([3.0, 0.0, 0.0], [0.0; 3]) - 3.0 * SQRT_2).abs() < 1e-12);
        // In step on two axes, and turning in a circle.
        assert!((one([3.0, 0.0, 0.0], [4.0, 0.0, 0.0]) - 5.0 * SQRT_2).abs() < 1e-12);
        assert!((one([3.0, 0.0, 0.0], [0.0, 3.0, 0.0]) - 3.0 * SQRT_2).abs() < 1e-12);
    }
}
