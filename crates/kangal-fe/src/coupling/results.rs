// SPDX-License-Identifier: AGPL-3.0-or-later
//! The results of a model: the forces of the constraints split over
//! supports, ties and links, what bolts and contacts carry, and the pressure
//! between the bodies. Design: `docs/design/mesh-connections.md`.

use super::assemble::{Owner, System};
use super::contact::{Bonding, Standing};
use super::equations::Note;
use super::error::CouplingError;
use super::model::Model;
use super::point_joint::PointJointForces;
use super::solve::Found;
use super::stiffness::weak_spring;
use super::tie::TieReport;
use super::vec3::{cross, sub, V3};
use crate::{recover, FeError, Solution, Stresses};
use kangal_field::Mesh;
use std::collections::BTreeMap;

/// Largest force left over in balance, relative to the largest force.
const BALANCE: f64 = 1e-6;
/// Rounding of the forces, relative to the largest sum of the magnitudes
/// that cancel in one of them: all there is when a body only moves.
const ROUNDING: f64 = 1e-12;

/// The result on one body: usable with `recover` and `write_fields`.
#[derive(Clone, Debug)]
pub struct BodySolution {
    /// The mesh the result belongs to (gaps of ties closed).
    pub mesh: Mesh,
    /// Displacements, and the forces of the supports of this body.
    pub solution: Solution,
    /// The forces that strain it: of loads, supports, beds and joints
    /// together. Half their work is its energy.
    pub inner: Vec<f64>,
    /// The forces of its beds on it.
    pub beds: Vec<f64>,
    /// The pressure of other bodies at its nodes.
    pub pressure: Vec<f64>,
    /// The sum of the forces of the weak springs that keep a floating body
    /// in place: next to nothing when its joints hold it.
    pub kept: f64,
}

/// The force and moment that go through a connection.
#[derive(Clone, Debug, PartialEq)]
pub struct Carried {
    pub name: String,
    /// On the first face of a tie, or on the face of a link.
    pub force: V3,
    /// About `about`.
    pub moment: V3,
    /// The centre of the common area, or the point of the link.
    pub about: V3,
}

/// How a contact stands and what it carries.
#[derive(Clone, Debug, PartialEq)]
pub struct ContactResult {
    pub carried: Carried,
    /// The area that touches.
    pub area: f64,
    /// The largest pressure.
    pub pressure: f64,
    /// The pressure at the nodes of the face that follows, numbered over all bodies.
    pub pressed: Vec<(usize, f64)>,
    /// The furthest the faces moved apart.
    pub gap: f64,
    pub standing: Standing,
    /// Of faces that are glued.
    pub bonding: Option<Bonding>,
}

/// What a bolt carries.
#[derive(Clone, Debug, PartialEq)]
pub struct BoltForces {
    pub name: String,
    pub preload: Option<f64>,
    /// Tension with all loads acting; negative is pressure, which a real
    /// bolt cannot carry.
    pub tension: f64,
    pub shear: f64,
    pub torque: f64,
    /// Bending moment at the head and at the nut.
    pub bending: [f64; 2],
}

/// Solution of a model.
#[derive(Clone, Debug)]
pub struct ModelSolution {
    pub bodies: Vec<BodySolution>,
    /// Displacement and rotation of each point.
    pub points: Vec<[f64; 6]>,
    /// Force and moment of the support of each point.
    pub point_reactions: Vec<[f64; 6]>,
    pub ties: Vec<Carried>,
    pub links: Vec<Carried>,
    pub bolts: Vec<BoltForces>,
    pub contacts: Vec<ContactResult>,
    /// The joints between points.
    pub joints: Vec<PointJointForces>,
    /// The largest pressure in each tie.
    pub tie_pressure: Vec<f64>,
    /// How many linear problems were solved.
    pub steps: usize,
    pub tie_reports: Vec<TieReport>,
    /// Redundant, doubled and ring-like equations met on the way.
    pub notes: Vec<Note>,
}

impl ModelSolution {
    /// Strain and stress at the nodes of one body.
    pub fn stresses(&self, model: &Model, body: usize) -> Result<Stresses, FeError> {
        let (Some(b), Some(own)) = (model.bodies.get(body), self.bodies.get(body)) else {
            return Err(FeError::BadReference);
        };
        recover(&own.mesh, &b.problem, &own.solution)
    }
}

impl Model {
    pub(super) fn results(
        &self,
        system: System,
        found: Found,
    ) -> Result<ModelSolution, CouplingError> {
        let layout = &system.layout;
        let u = &found.u;
        let shares = self.shares(&system, &found)?;
        let mut pressure = vec![0.0f64; layout.nodes()];
        let mut raise = |values: BTreeMap<usize, f64>| {
            for (n, p) in values {
                pressure[n] = pressure[n].max(p);
            }
        };
        let mut tie_pressure = Vec::with_capacity(self.ties.len());
        for (interface, forces) in system.tied.iter().zip(&shares.tied) {
            let sides = interface.sides.each_ref().map(|s| s.pressure(forces));
            let largest = sides[0].values().copied().fold(0.0, f64::max);
            tie_pressure.push(largest);
            sides.into_iter().for_each(&mut raise);
        }
        let mut contacts = Vec::with_capacity(self.contacts.len());
        let ends = found.plans.iter().zip(&found.outcomes);
        for ((plan, outcome), bonding) in ends.zip(&found.bondings) {
            let leader = &plan.interface.sides[usize::from(plan.first_follows)];
            raise(leader.pressure(&outcome.forces));
            raise(outcome.pressure.clone());
            let first = plan.interface.sides[0].numbers();
            let mut carried = Carried::none(&plan.name, plan.interface.centre);
            for (n, f) in outcome.forces.iter().filter(|f| first.contains(f.0)) {
                carried.add(system.place(*n), *f);
            }
            contacts.push(ContactResult {
                carried,
                area: outcome.area,
                pressure: outcome.pressure.values().copied().fold(0.0, f64::max),
                pressed: outcome.pressure.iter().map(|(n, p)| (*n, *p)).collect(),
                gap: outcome.gap,
                standing: outcome.standing,
                bonding: *bonding,
            });
        }
        let bolts = self.bolts.iter().enumerate().map(|(i, b)| {
            let q = system.beams[i].end_forces(&self.ends_of(&system, i, u), found.slack[i]);
            BoltForces {
                name: b.name.clone(),
                preload: b.preload,
                tension: q.tension,
                shear: q.shear,
                torque: q.torque,
                bending: q.bending,
            }
        });
        let six = |v: &[f64], i: usize| -> [f64; 6] {
            std::array::from_fn(|k| v[layout.of_point(i) + k])
        };
        let count = self.points.len();
        let bodies = (0..self.bodies.len()).map(|i| {
            let range = layout.of_body(i);
            let displacement = u[range.clone()].to_vec();
            let (body, mesh) = (&self.bodies[i], &system.meshes[i]);
            let refused = |_| CouplingError::BadReference(format!("a bed of {}", body.name));
            let beds = body.beds.force(&displacement).map_err(refused)?;
            let weak = if body.floats {
                weak_spring(body, mesh)
            } else {
                0.0
            };
            // The matrix also holds the beds and the weak springs.
            let mut inner = shares.stiffness[range.clone()].to_vec();
            for ((f, bed), u) in inner.iter_mut().zip(beds.values()).zip(&displacement) {
                *f += bed - weak * u;
            }
            Ok(BodySolution {
                mesh: mesh.clone(),
                inner,
                beds: beds.values().to_vec(),
                pressure: pressure[range.start / 3..range.end / 3].to_vec(),
                kept: weak * displacement.iter().map(|x| x.abs()).sum::<f64>(),
                solution: Solution {
                    displacement,
                    reaction: shares.reaction[range].to_vec(),
                },
            })
        });
        Ok(ModelSolution {
            bodies: bodies.collect::<Result<_, CouplingError>>()?,
            points: (0..count).map(|i| six(u, i)).collect(),
            point_reactions: (0..count).map(|i| six(&shares.reaction, i)).collect(),
            ties: (self.ties.iter().zip(&system.tied).zip(&shares.tied))
                .map(|((t, interface), forces)| {
                    let mut own = Carried::none(&t.name, interface.centre);
                    for (n, f) in forces {
                        if interface.sides[0].nodes.contains_key(n) {
                            own.add(system.place(*n), *f);
                        }
                    }
                    own
                })
                .collect(),
            links: shares.links,
            bolts: bolts.collect(),
            contacts,
            joints: self.joint_forces(layout, u, &shares.joints),
            tie_pressure,
            steps: found.steps,
            tie_reports: system.ties,
            notes: system.transform.notes,
        })
    }

    /// Splits the forces the constraints put on the freedoms.
    fn shares(&self, system: &System, found: &Found) -> Result<Shares, CouplingError> {
        let u = &found.u;
        let mut force = vec![0.0; u.len()];
        system.stiffness.matvec(u, &mut force);
        let largest = |v: &[f64]| kangal_field::largest(v.iter().map(|x| x.abs()));
        let stiffness = force.clone();
        let scale = largest(&force).max(largest(&found.load));
        for (r, f) in force.iter_mut().zip(&found.load) {
            *r -= f;
        }
        let split = system.transform.multipliers(&force);
        let cancelled = system.stiffness.largest_row_magnitude(u);
        let scale = scale.max(cancelled * (ROUNDING / BALANCE));
        let off = split.unbalanced / scale.max(f64::MIN_POSITIVE);
        // Also refuses a solution that is not a number.
        if !(off <= BALANCE && u.iter().all(|x| x.is_finite())) {
            return Err(CouplingError::Unbalanced(off));
        }
        let mut out = Shares {
            stiffness,
            reaction: vec![0.0; u.len()],
            tied: vec![BTreeMap::new(); self.ties.len()],
            joints: vec![Default::default(); self.joints.len()],
            links: (self.links.iter())
                .map(|l| Carried::none(&l.name, self.points[l.point].place))
                .collect(),
        };
        let nodes = system.layout.nodes();
        (system.constraints).each_force(&split.values, |group, freedom, f| {
            let (node, axis) = (freedom / 3, freedom % 3);
            let along = || [0, 1, 2].map(|k| if k == axis { f } else { 0.0 });
            match system.owners[group as usize] {
                Owner::Support(_) | Owner::Point(_) => out.reaction[freedom] += f,
                Owner::Unused => {}
                Owner::Tie(i) => out.tied[i].entry(node).or_insert([0.0; 3])[axis] += f,
                Owner::Link(i) if node < nodes => out.links[i].add(system.place(node), along()),
                Owner::Link(_) => {}
                Owner::Joint(i) => {
                    let own = freedom - system.layout.of_point(0);
                    if own / 6 == self.joints[i].from {
                        let (force, moment) = &mut out.joints[i];
                        match own % 6 {
                            k @ 0..=2 => force[k] += f,
                            k => moment[k - 3] += f,
                        }
                    }
                }
            }
        });
        Ok(out)
    }
}

/// The forces of the constraints on the freedoms.
struct Shares {
    /// The stiffness times the displacement.
    stiffness: Vec<f64>,
    /// Of supports, by freedom.
    reaction: Vec<f64>,
    /// Of each tie on the nodes of both its bodies.
    tied: Vec<BTreeMap<usize, V3>>,
    links: Vec<Carried>,
    /// Of the equations of each joint, force and moment on its first point.
    joints: Vec<(V3, V3)>,
}

impl Carried {
    fn none(name: &str, about: V3) -> Carried {
        Carried {
            name: name.to_string(),
            force: [0.0; 3],
            moment: [0.0; 3],
            about,
        }
    }

    fn add(&mut self, place: V3, force: V3) {
        let moment = cross(sub(place, self.about), force);
        for k in 0..3 {
            self.force[k] += force[k];
            self.moment[k] += moment[k];
        }
    }
}
