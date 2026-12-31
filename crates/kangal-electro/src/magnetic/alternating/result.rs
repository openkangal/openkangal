// SPDX-License-Identifier: AGPL-3.0-or-later
//! What comes out of a computation at one frequency.

use super::circuits::CircuitState;
use super::core::peak;
use super::faces::{self, BySkin, Carrying};
use super::model::{AlternatingModel, DriveWay};
use super::solve::parted;
use super::system::Answers;
use super::wound::WireLoss;
use crate::electric::BodyForce;
use crate::magnetic::equations::Equations;
use crate::magnetic::fields::{at_places, energies, forces};
use crate::magnetic::laws::Slope;
use crate::magnetic::potential::gradients;
use crate::ElectroError;
use kangal_field::edge::{EdgeOrder, MOST};
use kangal_field::vec3::{add, dot, V3};
use kangal_field::Bary;
use kangal_linsolve::c64;

/// A vector that swings: its part in step with 0° and the one a quarter of
/// a turn before it, both effective.
pub type Phasor = [V3; 2];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AlternatingState {
    /// V·s/mm², in the middle of each element and at its corners.
    pub flux: Vec<Phasor>,
    pub corner_flux: Vec<[Phasor; 4]>,
    /// A/mm², of the currents given and driven, likewise.
    pub current: Vec<Phasor>,
    pub corner_current: Vec<[Phasor; 4]>,
    /// W/mm³, the mean over time and over each element, of what the field
    /// drives. Of a wound coil what its wire loses beyond a steady current,
    /// when the wire is known.
    pub heat: Vec<f64>,
    /// W in each region.
    pub losses: Vec<f64>,
    /// Ω by rows, in the order of the drives: the voltage at one for 1 A in
    /// the other. Of a wound coil without the resistance of its wire, and
    /// without what sheets and cores lose; with what a known wire loses
    /// beyond a steady current.
    pub impedance: Vec<Vec<c64>>,
    /// J, the mean over time in the room, without what lies beyond.
    pub energy: f64,
    /// The mean over time on each region; of the room 0.
    pub forces: Vec<BodyForce>,
    /// Of each element, over that of empty space.
    pub permeability: Vec<f64>,
    /// Rounds until the iron settled.
    pub rounds: usize,
    /// How far the heat in solid metal and what the drives put in are apart,
    /// as a part of it.
    pub balance: f64,
    /// A, of each drive: as given, or as its circuit lets flow.
    pub drives: Vec<c64>,
    pub circuits: Vec<CircuitState>,
    /// The regions that go by their skin. There is no field in them; their
    /// heat is in the elements at their faces.
    pub by_skin: Vec<BySkin>,
}

/// The potential with the currents there are.
pub(super) struct Swing {
    /// In its two parts, at every unknown.
    pub potential: [Vec<f64>; 2],
    /// By element, `Σ u e` in its two parts.
    pub level: Vec<Phasor>,
}

impl Swing {
    pub fn of(model: &AlternatingModel, equations: &Equations, answers: &Answers) -> Swing {
        let mut sum = vec![c64::default(); equations.space.size()];
        for (d, a) in model.drives.iter().zip(&answers.potential) {
            for (s, a) in sum.iter_mut().zip(a) {
                *s += d.current * *a;
            }
        }
        let mut level = vec![[[0.0; 3]; 2]; model.mesh.tets.len()];
        let solid = model.drives.iter().filter_map(|d| match &d.way {
            DriveWay::Solid(s) => Some(s),
            DriveWay::Wound { .. } => None,
        });
        for (i, s) in solid.enumerate() {
            let u = (model.drives.iter().zip(&answers.level))
                .fold(c64::default(), |sum, (d, l)| sum + d.current * l[i]);
            for (t, e) in &s.field {
                let own = &mut level[*t as usize];
                add(&mut own[0], u.re, *e);
                add(&mut own[1], u.im, *e);
            }
        }
        Swing {
            potential: parted(&sum),
            level,
        }
    }
}

/// The current density the field drives at a point of an element:
/// `-jω σ (A - Σ u e)`.
fn driven(
    equations: &Equations,
    swing: &Swing,
    t: usize,
    g: &[V3; 4],
    l: &Bary,
    strength: f64,
) -> Phasor {
    let own: [usize; MOST] = equations.space.of_tet(t);
    let value = equations.functions(t, g, l).value;
    let [re, im] = [0, 1].map(|part| {
        let mut a = swing.level[t][part].map(|v| -v);
        let functions = own.iter().zip(&value).take(equations.space.order.count());
        for (i, n) in functions {
            add(&mut a, swing.potential[part][*i], *n);
        }
        a
    });
    [im.map(|v| strength * v), re.map(|v| -strength * v)]
}

pub(super) fn collected(
    model: &AlternatingModel,
    equations: &Equations,
    answers: Answers,
    swing: &Swing,
    carrying: &[Carrying],
) -> Result<AlternatingState, ElectroError> {
    let mesh = model.mesh;
    let turning = model.turning();
    let second = equations.space.order != EdgeOrder::First;
    let [re, im] = [
        at_places(equations, &swing.potential[0])?,
        at_places(equations, &swing.potential[1])?,
    ];
    let mut out = AlternatingState {
        flux: re
            .flux
            .iter()
            .zip(&im.flux)
            .map(|(a, b)| [*a, *b])
            .collect(),
        corner_flux: (re.corner_flux.iter().zip(&im.corner_flux))
            .map(|(a, b)| std::array::from_fn(|k| [a[k], b[k]]))
            .collect(),
        current: given(model),
        losses: vec![0.0; model.materials.len()],
        drives: model.drives.iter().map(|d| d.current).collect(),
        ..AlternatingState::default()
    };
    // The potential goes on into what is not computed, but means nothing.
    for (t, _) in model.is_hollow().iter().enumerate().filter(|(_, h)| **h) {
        out.flux[t] = Phasor::default();
        out.corner_flux[t] = Default::default();
    }
    out.corner_current = out.current.iter().map(|j| [*j; 4]).collect();
    let corner = |k: usize| std::array::from_fn(|i| f64::from(u8::from(i == k)));
    let mut solid = 0.0;
    let mut at_faces = vec![0.0; mesh.tets.len()];
    for f in carrying {
        let watts = faces::heat(f, equations, swing, turning)?;
        at_faces[f.tet as usize] += watts;
        solid += watts;
    }
    for t in 0..mesh.tets.len() {
        let region = mesh.region[t] as usize;
        let volume = mesh.volume(t);
        let conductivity = model.inside(mesh.region[t]);
        let heat = if conductivity > 0.0 {
            let (g, _) = gradients(mesh, t)?;
            let strength = turning * conductivity;
            let at = |l: &Bary| driven(equations, swing, t, &g, l, strength);
            out.current[t] = at(&[0.25; 4]);
            out.corner_current[t] = std::array::from_fn(|k| at(&corner(k)));
            let rule = mesh.element(t, second).product_rule();
            let one = |(l, w): &(Bary, f64)| {
                let [a, b] = at(l);
                w * (dot(a, a) + dot(b, b)) / conductivity
            };
            let heat: f64 = rule.iter().map(one).sum();
            solid += volume * heat;
            heat
        } else if let Some(s) = model.sheets[region] {
            // Even over the thickness of a sheet: σ (ω d B)² / 12 with the
            // effective flux density.
            let (g, _) = gradients(mesh, t)?;
            let square = |l: &Bary, a: &[f64]| {
                let b = equations.flux_at(t, &g, l, a);
                dot(b, b)
            };
            let one = |(l, w): &(Bary, f64)| {
                w * (square(l, &swing.potential[0]) + square(l, &swing.potential[1]))
            };
            let mean: f64 = equations.rule().iter().map(one).sum();
            s.conductivity * (turning * s.thickness).powi(2) * mean / 12.0
        } else if let Some(core) = model.cores[region] {
            let (g, _) = gradients(mesh, t)?;
            let one = |(l, w): &(Bary, f64)| {
                let b = [0, 1].map(|p| equations.flux_at(t, &g, l, &swing.potential[p]));
                w * core.at(model.frequency, peak(&b))
            };
            equations.rule().iter().map(one).sum()
        } else {
            0.0
        };
        let heat = heat + at_faces[t] / volume;
        out.heat.push(heat);
        out.losses[region] += volume * heat;
    }
    let slopes = equations.frozen.iter().flatten();
    // Of one that differs by direction the mean one.
    let level = |s: &Slope| (s[0][0] + s[1][1] + s[2][2]) / 3.0;
    out.permeability = slopes
        .map(|s| {
            let level = level(s);
            if level > 0.0 {
                1.0 / (crate::MU_0 * level)
            } else {
                // Nothing is computed there.
                1.0
            }
        })
        .collect();
    // The mean of a square over time is that of the effective value, so the
    // two parts add up.
    for a in &swing.potential {
        out.energy += energies(equations, a)?.iter().sum::<f64>();
        let own = forces(equations, a)?;
        if out.forces.is_empty() {
            out.forces = own;
        } else {
            for (sum, f) in out.forces.iter_mut().zip(own) {
                add(&mut sum.force, 1.0, f.force);
                add(&mut sum.torque, 1.0, f.torque);
            }
        }
    }
    let wires = WireLoss::of(model, equations, &answers)?;
    let mut put_in = 0.0;
    for (row, a) in answers.impedance.iter().zip(&model.drives) {
        for (z, b) in row.iter().zip(&model.drives) {
            put_in += (a.current.conj() * *z * b.current).re;
        }
    }
    let size = solid.abs().max(put_in.abs());
    out.balance = if size > 0.0 {
        (solid - put_in).abs() / size
    } else {
        0.0
    };
    out.impedance = answers.impedance;
    if let Some(wires) = wires {
        for (t, more) in wires.heat.iter().enumerate() {
            out.heat[t] += more;
            out.losses[mesh.region[t] as usize] += mesh.volume(t) * more;
        }
        wires.add_to(&mut out.impedance);
    }
    Ok(out)
}

/// The density in wound coils, which is given.
fn given(model: &AlternatingModel) -> Vec<Phasor> {
    let mut out = vec![[[0.0; 3]; 2]; model.mesh.tets.len()];
    for d in &model.drives {
        let DriveWay::Wound { turns, density, .. } = &d.way else {
            continue;
        };
        for (t, j) in density {
            let own = &mut out[*t as usize];
            add(&mut own[0], turns * d.current.re, *j);
            add(&mut own[1], turns * d.current.im, *j);
        }
    }
    out
}
