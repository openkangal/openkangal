// SPDX-License-Identifier: AGPL-3.0-or-later
//! The electric field as the bodies see it: on their skins and as a whole.

use super::gap::{self, GapStart};
use super::leaking::LeakResult;
use super::skins::{Means, Skins};
use super::space::Space;
use super::{ElectricCase, MadeOf};
use crate::structure::BodyRange;
use crate::FieldRounds;
use glam::DVec3;
use kangal_electro::electric::{Conductor, ElectricState};

/// What an electrostatic computation says.
#[derive(Clone, Debug, Default)]
pub struct ElectricResult {
    /// The skins of the bodies one after the other, each with nodes of its
    /// own; the triangles of a face stand together.
    pub nodes: Vec<DVec3>,
    pub triangles: Vec<[u32; 3]>,
    /// The face of its body each triangle lies on.
    pub faces: Vec<u32>,
    pub bodies: Vec<BodyRange>,
    /// V, at the nodes.
    pub potential: Vec<f64>,
    /// V/mm, at the nodes: of an insulator that inside it, of a conductor
    /// that outside its skin.
    pub field: Vec<DVec3>,
    /// The field at the nodes over the strength of what it is in: the most
    /// of all that meets there. Empty when no strength is known.
    pub share: Vec<f64>,
    pub electrodes: Vec<ElectrodeResult>,
    /// F, by rows, in the order of the electrodes: the matrix of Maxwell.
    pub capacitance: Vec<Vec<f64>>,
    pub of_bodies: Vec<ElectricBodyResult>,
    /// V/mm, the strongest in the middle of an element of the room.
    pub around: f64,
    pub around_share: Option<f64>,
    /// J.
    pub energy: f64,
    pub elements: usize,
    pub mesh_nodes: usize,
    /// What is left of the equations, as a part of the largest charge.
    pub remainder: f64,
    /// Of a voltage that has settled or alternates. The field is then that at
    /// its peak, and of one that has settled there are no capacitances.
    pub leak: Option<LeakResult>,
    /// When the gas in the room starts to conduct, or why that is not known;
    /// `None` when it was not asked for.
    pub start: Option<Result<GapStart, String>>,
    /// The electrodes that hang free.
    pub floating: Vec<String>,
    /// What the meshes gave when it was refined.
    pub finer: Option<FieldRounds>,
    pub notes: Vec<String>,
}

/// A conductor: a source with its metal, or metal that hangs free.
#[derive(Clone, Debug, PartialEq)]
pub struct ElectrodeResult {
    pub name: String,
    /// V.
    pub voltage: f64,
    /// C.
    pub charge: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ElectricBodyResult {
    pub name: String,
    /// V/mm, in the middle of an element; `None` in a conductor.
    pub strongest: Option<f64>,
    /// That over the strength, when it is known.
    pub share: Option<f64>,
    /// N.
    pub force: DVec3,
    /// N·mm, about the origin.
    pub torque: DVec3,
}

impl ElectricResult {
    /// F, between two electrodes, the one a drawing of a circuit shows; of
    /// one with itself that to what is far away.
    pub fn between(&self, i: usize, j: usize) -> f64 {
        match i == j {
            true => self.capacitance[i].iter().sum(),
            false => -self.capacitance[i][j],
        }
    }

    /// The largest part of a strength that is used anywhere.
    pub fn most_used(&self) -> Option<f64> {
        let all = self.of_bodies.iter().map(|b| b.share);
        (all.chain([self.around_share]).flatten()).reduce(kangal_field::larger)
    }

    /// V/mm, anywhere.
    pub fn strongest(&self) -> f64 {
        let all = self.of_bodies.iter().filter_map(|b| b.strongest);
        all.fold(self.around, kangal_field::larger)
    }
}

/// The `θ` at which `a cos θ - b sin θ` is longest: 0 when `b` is 0.
pub(super) fn when_longest(a: DVec3, b: DVec3) -> f64 {
    0.5 * (-2.0 * a.dot(b)).atan2(a.length_squared() - b.length_squared())
}

/// The vector `a cos θ - b sin θ` where it is longest: `a` when `b` is 0.
fn longest(a: DVec3, b: DVec3) -> DVec3 {
    let (sin, cos) = when_longest(a, b).sin_cos();
    a * cos - b * sin
}

/// `ahead`: the potential and the field a quarter of a turn before `state`,
/// of a voltage that alternates.
pub(super) fn electric_result(
    case: &ElectricCase,
    space: &Space,
    conductors: &[Conductor],
    state: &ElectricState,
    ahead: Option<&ElectricState>,
) -> ElectricResult {
    // Of each region the strength, and whether there is a field in it.
    let mut strength = vec![case.around.strength];
    let mut open = vec![true];
    for b in &case.bodies {
        strength.push(match b.made_of {
            MadeOf::Insulator(i) => i.strength,
            MadeOf::Conductor => None,
        });
        open.push(b.made_of != MadeOf::Conductor);
    }
    let mut strongest = vec![0.0f64; open.len()];
    for (t, (e, r)) in state.field.iter().zip(&space.mesh.region).enumerate() {
        let most = &mut strongest[*r as usize];
        let e = DVec3::from(*e);
        let own = ahead.map_or(e, |b| longest(e, b.field[t].into()));
        *most = kangal_field::larger(*most, own.length());
    }
    let share = |r: usize| strength[r].map(|s| strongest[r] / s);
    let means = |of: &ElectricState| -> Vec<Option<Means>> {
        let one = |r| Means::of(space, r as u32, |t, k| of.corner_field[t][k]);
        (0..open.len()).map(|r| open[r].then(|| one(r))).collect()
    };
    let (means, before) = (means(state), ahead.map(means));
    let mut out = ElectricResult {
        electrodes: (conductors.iter().zip(&state.voltages).zip(&state.charges))
            .map(|((c, voltage), charge)| ElectrodeResult {
                name: c.name.clone(),
                voltage: *voltage,
                charge: *charge,
            })
            .collect(),
        capacitance: state.capacitance.clone(),
        of_bodies: (case.bodies.iter().enumerate())
            .map(|(b, body)| ElectricBodyResult {
                name: body.name.clone(),
                strongest: open[b + 1].then_some(strongest[b + 1]),
                share: share(b + 1),
                force: state.forces[b + 1].force.into(),
                torque: state.forces[b + 1].torque.into(),
            })
            .collect(),
        around: strongest[0],
        around_share: share(0),
        energy: state.energy,
        elements: space.mesh.tets.len(),
        mesh_nodes: space.mesh.nodes.len(),
        remainder: state.remainder,
        ..ElectricResult::default()
    };
    out.start = (case.gas.as_ref()).map(|gas| gap::start(case, space, gas, state, ahead));
    let skins = Skins::of(space);
    for (v, region) in &skins.of {
        let here = |r: usize| {
            let own = means[r].as_ref()?.at(*v)?;
            Some(match &before {
                None => own,
                Some(b) => longest(own, b[r].as_ref()?.at(*v)?),
            })
        };
        let around = (0..means.len()).filter_map(here);
        let strongest = || around.reduce(|a, b| if b.length() > a.length() { b } else { a });
        let field = here(*region).or_else(strongest).unwrap_or_default();
        out.field.push(field);
        let volts = state.potential[*v];
        out.potential.push(match ahead {
            Some(b) if b.potential[*v] != 0.0 => volts.hypot(b.potential[*v]),
            _ => volts,
        });
        let used = |r: usize| Some(here(r)?.length() / strength[r]?);
        let most = (0..means.len())
            .filter_map(used)
            .fold(0.0, kangal_field::larger);
        out.share.push(most);
    }
    (out.nodes, out.triangles) = (skins.nodes, skins.triangles);
    (out.faces, out.bodies) = (skins.faces, skins.bodies);
    if strength.iter().all(Option::is_none) {
        out.share.clear();
    }
    out
}
