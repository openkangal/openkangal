// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a response by modes needs from a structure: the modes, and how its
//! loads and its base push them. `kangal-response` does the rest; here its
//! weights become displacements and stresses at nodes
//! (docs/design/response-by-modes.md).

use super::by_place::unstrained;
use super::check::{check, check_loads, density, refuse};
use super::linear::{can_open, loaded_error, moves, options, settled, Linear, Shape};
use super::loads::body_loads;
use super::loose::grounded;
use super::modes::prestress;
use super::statics::compute_structure_on;
use super::strained::{strained_bodies, stress_of, Strained};
use super::{turns, Load, Structure, StructureResult};
use crate::compute::{solve_error, start, unloaded};
use crate::frequency::TONNE_PER_MM3;
use crate::{AnalysisError, Axes, Hold, Meshed, Stage, Watch, MAX_MODES};
use glam::DVec3;
use kangal_fe::loaded::{modal_basis, Push};
use kangal_field::Mesh;
use kangal_response::{Coverage, Curve, Damping, Drive, Excitation, Layout, Modes, Quantity};
use std::f64::consts::TAU;

/// What shakes a structure, at the value 1.
#[derive(Clone, Debug, PartialEq)]
pub enum Shake {
    /// Loads that rise and fall together.
    Loads(Vec<Load>),
    /// All restraints move along this direction (any length).
    Base(DVec3),
    /// Only these restraints move along it, by their numbers in the
    /// structure; the others stand still. They hold their faces along it.
    Supports { which: Vec<usize>, along: DVec3 },
}

/// The modes of a structure and what shakes them, with the patterns of the
/// displacement at all nodes.
#[derive(Clone, Debug)]
pub struct ModalBasis {
    pub shape: Shape,
    /// kg.
    pub mass: f64,
    /// Hz, rising.
    pub frequencies: Vec<f64>,
    /// The part of the mass that moves with each mode along X, Y and Z.
    pub participation: Vec<[f64; 3]>,
    /// The largest remainder of the equations of the modes.
    pub remainder: f64,
    pub notes: Vec<String>,
    shakes: Vec<Shaken>,
    /// Three numbers per node (mm), in the order of [`Layout`].
    displacement: Vec<Vec<f64>>,
    bodies: Vec<Strained>,
}

#[derive(Clone, Debug)]
struct Shaken {
    forces: Vec<f64>,
    whole: f64,
    base: bool,
    /// Its motion at rest strains the structure: some supports move and
    /// others do not.
    strains: bool,
}

/// Prepares responses with the lowest `modes` modes. A structure that nothing
/// holds gets its motions as a whole besides, first and with 0 Hz; only loads
/// shake it. `state`: the loads and
/// the static result the structure stands under all the time, if any.
pub fn modal_basis_on(
    structure: &Structure,
    meshed: &[&Meshed],
    shakes: &[Shake],
    modes: usize,
    state: Option<(&[Load], &StructureResult)>,
    watch: &mut Watch,
) -> Result<ModalBasis, AnalysisError> {
    check(structure)?;
    if !(1..=MAX_MODES).contains(&modes) {
        return Err(AnalysisError::BadInput("the number of modes"));
    }
    start(watch, Stage::Solve)?;
    let mut notes = Vec::new();
    let held = as_it_stands(structure, state.map(|s| s.1), &mut notes);
    let densities = densities(structure)?;
    let floats = !grounded(&held);
    if let Some((loads, _)) = state {
        if floats && turns::turns(loads) {
            return Err(refuse(
                "nothing holds what turns, so it has no place to vibrate about: hold the bodies"
                    .into(),
            ));
        }
        turns::left_out(loads, &mut notes);
    }
    if floats && !shakes.iter().all(|s| matches!(s, Shake::Loads(_))) {
        return Err(refuse(
            "nothing holds the bodies, so no base can shake them: hold them, or shake them by loads"
                .into(),
        ));
    }
    let mut given = Vec::with_capacity(shakes.len());
    for shake in shakes {
        given.push(Given::of(&held, meshed, shake, watch)?);
    }
    let pushes: Vec<Push> = given.iter().map(Given::push).collect();
    let stress = state.map(|s| prestress(structure, s)).transpose()?;
    let (linear, free) = if floats {
        Linear::free(&held, meshed)?
    } else {
        (Linear::new(&held, meshed)?, Vec::new())
    };
    let found = modal_basis(
        linear.subject(),
        &densities,
        modes,
        &pushes,
        &free,
        stress.as_deref(),
        &options(&watch.stopped),
    )
    .map_err(|e| loaded_error(e, "it buckles under the loads it stands under"))?;

    let shape = Shape::of(meshed);
    let carried = given.iter().map(|g| match g {
        Given::Base(d) => d.repeat(shape.nodes.len()),
        Given::Carried(u) => u.clone(),
        Given::Forces(_) => Vec::new(),
    });
    let mut displacement: Vec<Vec<f64>> = Vec::with_capacity(modes + 2 * given.len());
    displacement.extend(found.modes.iter().map(|m| m.shape.clone()));
    displacement.extend(found.pushed.iter().map(|p| p.rest.clone()));
    displacement.extend(carried);
    let shaken = found.pushed.into_iter().zip(&given).map(|(p, g)| Shaken {
        forces: p.forces,
        whole: p.whole,
        base: !matches!(g, Given::Forces(_)),
        strains: matches!(g, Given::Carried(_)),
    });
    Ok(ModalBasis {
        shape,
        mass: 1000.0 * found.mass,
        frequencies: (found.modes.iter())
            .map(|m| m.omega2.max(0.0).sqrt() / TAU)
            .collect(),
        participation: found.modes.iter().map(|m| m.participation).collect(),
        remainder: kangal_field::largest(found.modes.iter().map(|m| m.remainder)),
        notes,
        shakes: shaken.collect(),
        displacement,
        bodies: strained_bodies(structure, meshed)?,
    })
}

/// `structure` with joints that hold as they stand in `state`.
pub(super) fn as_it_stands<'a>(
    structure: &Structure<'a>,
    state: Option<&StructureResult>,
    notes: &mut Vec<String>,
) -> Structure<'a> {
    match can_open(structure) {
        true => settled(structure, state, notes),
        false => structure.clone(),
    }
}

/// t/mm³, of every body.
pub(super) fn densities(structure: &Structure) -> Result<Vec<f64>, AnalysisError> {
    let of = |b: &super::Body| density(b, "its vibration").map(|d| d * TONNE_PER_MM3);
    structure.bodies.iter().map(of).collect()
}

/// A shake as the element layer takes it.
pub(super) enum Given {
    Forces(Vec<f64>),
    Base([f64; 3]),
    /// The displacement at rest of all nodes when some supports move by 1.
    Carried(Vec<f64>),
}

/// `structure` with its restraints `which` moved by 1 mm along `d`.
fn moved<'a>(
    structure: &Structure<'a>,
    which: &[usize],
    d: DVec3,
) -> Result<Structure<'a>, AnalysisError> {
    let mut out = structure.clone();
    // The others hold at rest.
    if moves(structure) {
        return Err(refuse(
            "a restraint moves its faces already: hold them at rest when supports shake the part"
                .into(),
        ));
    }
    for &i in which {
        let Some(own) = out.restraints.get_mut(i) else {
            return Err(AnalysisError::BadInput("a support that is not there"));
        };
        let holds =
            match own.hold {
                Hold::Clamp => [Some(0.0); 3],
                Hold::Directions {
                    axes: Axes::Part,
                    values,
                } => values,
                _ => return Err(refuse(
                    "only faces that are clamped, or held along the axes of the part, can move by \
                     themselves"
                        .into(),
                )),
            };
        let along = d.to_array();
        if (0..3).any(|k| holds[k].is_none() && along[k].abs() > 1e-9) {
            return Err(refuse(
                "the support that moves does not hold its faces along the shaking".into(),
            ));
        }
        own.hold = Hold::Directions {
            axes: Axes::Part,
            values: [0, 1, 2].map(|k| holds[k].map(|_| along[k])),
        };
    }
    Ok(out)
}

impl Given {
    pub(super) fn of(
        structure: &Structure,
        meshed: &[&Meshed],
        shake: &Shake,
        watch: &mut Watch,
    ) -> Result<Given, AnalysisError> {
        match shake {
            Shake::Supports { which, along } => {
                let d = (along.try_normalize())
                    .ok_or(AnalysisError::BadInput("the direction of the shaking"))?;
                // What it is warm by moves nothing here.
                let still = unstrained(&moved(structure, which, d)?);
                let r = compute_structure_on(&still, meshed, &[], watch)?;
                let u = r.field.displacement.iter();
                Ok(Given::Carried(u.flat_map(DVec3::to_array).collect()))
            }
            Shake::Base(d) => match d.try_normalize() {
                Some(d) => Ok(Given::Base(d.into())),
                None => Err(AnalysisError::BadInput("the direction of the shaking")),
            },
            Shake::Loads(loads) => {
                if loads.iter().any(|l| matches!(l, Load::Heat { .. })) {
                    return Err(refuse("warming does not shake a structure".into()));
                }
                check_loads(structure, loads)?;
                let meshes: Vec<Mesh> = meshed.iter().map(|m| (*m.mesh).clone()).collect();
                let own = body_loads(structure, &meshes, loads)?;
                Ok(Given::Forces(
                    own.into_iter().flat_map(|l| l.forces).collect(),
                ))
            }
        }
    }

    fn push(&self) -> Push<'_> {
        match self {
            Given::Forces(f) => Push::Forces(f),
            Given::Base(d) => Push::Base(*d),
            Given::Carried(u) => Push::Carried(u),
        }
    }
}

impl ModalBasis {
    pub fn layout(&self) -> Layout {
        Layout {
            modes: self.frequencies.len(),
            excitations: self.shakes.len(),
        }
    }

    /// The modes with their damping, for `kangal-response`.
    pub fn modes(&self, damping: &Damping) -> Result<Modes, AnalysisError> {
        Modes::new(&self.frequencies, damping).map_err(|e| refuse(e.to_string()))
    }

    /// Shake number `i` with its course over time or frequency; for a base
    /// the curve gives `quantity` (mm, mm/s, mm/s²).
    pub fn excitation(&self, i: usize, curve: Curve, quantity: Quantity, phase: f64) -> Excitation {
        let own = &self.shakes[i];
        Excitation {
            forces: own.forces.clone(),
            drive: if own.base {
                Drive::Base(quantity)
            } else {
                Drive::Force
            },
            curve,
            phase,
        }
    }

    /// Are there enough modes for shake `i` up to `highest` Hz?
    pub fn coverage(&self, i: usize, modes: &Modes, highest: f64) -> Coverage {
        let excitation = self.excitation(i, Curve::constant(1.0), Quantity::Acceleration, 0.0);
        Coverage::of(modes, &excitation, self.shakes[i].whole, highest)
    }

    /// Is shake `i` a motion of the restraints?
    pub(super) fn is_base(&self, i: usize) -> bool {
        self.shakes.get(i).is_some_and(|s| s.base)
    }

    /// Does the motion of the restraints of shake `i` strain the structure?
    /// Then its displacements and stresses are those seen from outside.
    pub fn strains(&self, i: usize) -> bool {
        self.shakes.get(i).is_some_and(|s| s.strains)
    }

    /// Does nothing hold it? Its first modes are its motions as a whole.
    pub fn floats(&self) -> bool {
        self.frequencies.first() == Some(&0.0)
    }

    /// The patterns of a study that uses only these shakes, in their order.
    pub(super) fn pick<'p>(&self, all: &[&'p [f64]], shakes: &[usize]) -> Vec<&'p [f64]> {
        let layout = self.layout();
        let rest = shakes.iter().map(|i| all[layout.rest(*i)]);
        let carried = shakes.iter().map(|i| all[layout.carried(*i)]);
        let modes = all[..layout.modes].iter().copied();
        modes.chain(rest).chain(carried).collect()
    }

    /// For each mode the strain energy in every body, N·mm, at a modal mass
    /// of 1: by it the damping of their materials counts.
    pub fn energies(&self) -> Result<Vec<Vec<f64>>, AnalysisError> {
        let of = |u: &Vec<f64>| {
            let mut rest = &u[..];
            let mut own = Vec::with_capacity(self.bodies.len());
            for Strained {
                mesh,
                material,
                law,
            } in &self.bodies
            {
                let (here, others) = rest.split_at(3 * mesh.nodes.len());
                rest = others;
                let material = unloaded(*material).material;
                let energy = match law {
                    Some(law) => law.energy(mesh, here),
                    None => kangal_fe::strain_energy(mesh, material, here),
                };
                own.push(energy.map_err(solve_error)?);
            }
            Ok(own)
        };
        let modes = self.displacement.iter().zip(&self.frequencies);
        // A motion as a whole strains nothing: every body counts alike, and
        // it is not damped anyway.
        let even = || Ok(vec![1.0; self.bodies.len()]);
        modes
            .map(|(u, f)| if *f == 0.0 { even() } else { of(u) })
            .collect()
    }

    /// The patterns of the displacement, three numbers per node, mm.
    pub fn displacement(&self) -> Vec<&[f64]> {
        self.displacement.iter().map(Vec::as_slice).collect()
    }

    /// The patterns of number `axis` (0 to 2) of the displacement at one node.
    pub fn at_node(&self, node: usize, axis: usize) -> Vec<f64> {
        let read = |p: &Vec<f64>| p.get(3 * node + axis).copied().unwrap_or(0.0);
        self.displacement.iter().map(read).collect()
    }

    /// The patterns of the stress, six numbers per node in the order of
    /// [`crate::StaticResult::stress`], MPa. Worked out at each call: keep
    /// them while results are looked at.
    pub fn stress(&self, watch: &Watch) -> Result<Vec<Vec<f64>>, AnalysisError> {
        let layout = self.layout();
        let of = |(i, u): (usize, &Vec<f64>)| {
            // Carried along as one it is not strained, nor moving freely.
            let strained = match i.checked_sub(layout.carried(0)) {
                Some(shake) => self.strains(shake),
                None => self.frequencies.get(i) != Some(&0.0),
            };
            if strained {
                self.stress_of(u, watch)
            } else {
                Ok(Vec::new())
            }
        };
        self.displacement.iter().enumerate().map(of).collect()
    }

    /// The stress at all nodes for a displacement of all nodes.
    pub fn stress_of(&self, u: &[f64], watch: &Watch) -> Result<Vec<f64>, AnalysisError> {
        stress_of(&self.bodies, u, watch)
    }
}
