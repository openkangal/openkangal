// SPDX-License-Identifier: AGPL-3.0-or-later
//! The results of a static case that are followed, and what each changes with
//! at a state (docs/design/adjoint.md, "Static").

use super::{node_at, of_the_mean, refuse};
use crate::compute::{condition_error, largest, solve_error};
use crate::narrow::stops;
use crate::supports::nodes;
use crate::{AnalysisError, Hold, Restraint};
use glam::DVec3;
use kangal_fe::adjoint::{forces_of, load_factor, smooth_stress, State, Within};
use kangal_fe::loaded::{buckling, BucklingRequest, Subject};
use kangal_fe::{Prestress, Problem, SolveOptions};
use kangal_field::Mesh;

/// The result that is followed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Followed {
    /// The largest von Mises stress, MPa.
    Stress,
    /// The same within `radius` of a place; none: of where it is largest now.
    StressNear { at: Option<DVec3>, radius: f64 },
    /// How far a place moves, mm: the one that moves most, or the point of
    /// the mesh nearest to this place.
    Displacement(Option<DVec3>),
    /// The work of the forces on the way they go, twice the energy they
    /// store, N mm: small for a stiff part.
    Compliance,
    /// The force of a support on the part along this unit way, N: of the
    /// one nearest to the place, or of the first.
    Reaction { at: Option<DVec3>, way: DVec3 },
    /// How many times the loads can grow until the part buckles, by the number
    /// of the way it does so, from 1.
    LoadFactor(usize),
}

impl Followed {
    pub fn unit(self) -> &'static str {
        match self {
            Followed::Stress | Followed::StressNear { .. } => "MPa",
            Followed::Displacement(_) => "mm",
            Followed::Compliance => "N mm",
            Followed::Reaction { .. } => "N",
            Followed::LoadFactor(_) => "",
        }
    }
}

/// What the displacements say of the result, and what they are followed with.
#[derive(Default)]
pub(super) struct Told {
    pub(super) value: f64,
    /// The mean whose change stands for that of the value; none: it has its own.
    pub(super) mean: Option<f64>,
    pub(super) by_motion: Vec<f64>,
    /// How it changes with the nodes while the displacements stay.
    pub(super) by_place: Vec<[f64; 3]>,
    /// Of a force on a support: the motion of its nodes that it is the work
    /// on. The result is this times `K u - f`.
    pub(super) with: Vec<f64>,
    pub(super) remarks: Vec<String>,
}

pub(super) fn displacement(
    mesh: &Mesh,
    asked: Option<DVec3>,
    u: &[f64],
) -> Result<Told, AnalysisError> {
    let at = |n: usize| DVec3::from_slice(&u[3 * n..3 * n + 3]);
    let n = node_at(mesh, asked, |n| at(n).length())?;
    let own = at(n);
    let value = own.length();
    let way = own
        .try_normalize()
        .ok_or_else(|| refuse("the place chosen does not move at all"))?;
    let mut by_motion = vec![0.0; u.len()];
    way.write_to_slice(&mut by_motion[3 * n..]);
    let at = mesh.nodes[n];
    Ok(Told {
        value,
        by_motion,
        remarks: vec![format!(
            "The displacement is that of the point of the mesh at ({:.2}, {:.2}, {:.2}) mm, along \
             the way it goes now.",
            at[0], at[1], at[2]
        )],
        ..Told::default()
    })
}

/// Where a stress is looked for.
#[derive(Clone, Copy)]
pub(super) struct Region {
    pub(super) at: Option<DVec3>,
    pub(super) radius: f64,
}

/// The largest stress of `von_mises`, at the nodes of `state`; `held`: the
/// nodes of the supports.
pub(super) fn stress(
    state: &State,
    von_mises: &[f64],
    region: Option<Region>,
    held: &[u32],
    stopped: fn() -> bool,
) -> Result<Told, AnalysisError> {
    let points: Vec<DVec3> = state.mesh.nodes.iter().copied().map(DVec3::from).collect();
    let everywhere = largest(&points, von_mises.iter().copied());
    let within = region.map(|r| Within {
        middle: r.at.unwrap_or(everywhere.at).to_array(),
        radius: r.radius,
    });
    let top = match within {
        None => everywhere,
        Some(w) => {
            let inside = |p: &DVec3| w.weight(p.to_array()).0 > 0.0;
            let own = points.iter().zip(von_mises);
            largest(&points, own.map(|(p, s)| if inside(p) { *s } else { 0.0 }))
        }
    };
    // Nor is a stress that is no number one.
    if !(top.value > 0.0) {
        return Err(refuse(match region {
            None => "there is no stress",
            Some(_) => {
                "there is no stress within the radius of the place looked at: take a larger one, \
                 or a place on the part"
            }
        }));
    }
    let smooth = smooth_stress(state, top.value, within, &stopped).map_err(condition_error)?;
    let mut remarks = vec![of_the_mean("largest stress", smooth.mean / top.value)];
    if let Some(w) = within {
        remarks.push(format!(
            "Only the stress within {:.2} mm of ({:.2}, {:.2}, {:.2}) mm was looked at; that \
             place stays while the surface moves.",
            w.radius, w.middle[0], w.middle[1], w.middle[2]
        ));
    }
    if held.iter().any(|n| points[*n as usize] == top.at) {
        remarks.push(
            "The largest stress is where the part is held. There it grows with every finer mesh, \
             and so does its change: do not design by it."
                .into(),
        );
    }
    Ok(Told {
        value: top.value,
        mean: Some(smooth.mean),
        by_motion: smooth.by_motion,
        by_place: smooth.by_place,
        remarks,
        ..Told::default()
    })
}

/// The support nearest to `at`, by its place among `restraints`.
fn nearest(
    restraints: &[Restraint],
    mesh: &Mesh,
    at: Option<DVec3>,
) -> Result<usize, AnalysisError> {
    let Some(at) = at else {
        return Ok(0);
    };
    let mut best = (0, f64::INFINITY);
    for (i, r) in restraints.iter().enumerate() {
        for &face in &r.faces {
            for &n in nodes(mesh, face).map_err(solve_error)? {
                let far = DVec3::from(mesh.nodes[n as usize]).distance_squared(at);
                if far < best.1 {
                    best = (i, far);
                }
            }
        }
    }
    Ok(best.0)
}

/// The force of a support; `forces`: the loads at the nodes, those that stand
/// for the warming among them.
pub(super) fn reaction(
    state: &State,
    restraints: &[Restraint],
    forces: &[f64],
    (at, way): (Option<DVec3>, DVec3),
    stopped: fn() -> bool,
) -> Result<Told, AnalysisError> {
    let mesh = state.mesh;
    let i = nearest(restraints, mesh, at)?;
    let own = restraints
        .get(i)
        .ok_or_else(|| refuse("nothing holds the part"))?;
    if matches!(own.hold, Hold::Slide) || !own.narrow.is_empty() {
        return Err(refuse(
            "the support looked at slides or holds edges: its force is followed only where it \
             holds faces in directions of its own",
        ));
    }
    let mut with = vec![0.0; state.displacement.len()];
    for &face in &own.faces {
        for &n in nodes(mesh, face).map_err(solve_error)? {
            let held = stops(own.hold, DVec3::from(mesh.nodes[n as usize]));
            let along: DVec3 = held.iter().map(|d| *d * d.dot(way)).sum();
            along.write_to_slice(&mut with[3 * n as usize..]);
        }
    }
    let inner = forces_of(mesh, state.elastic, state.displacement, &stopped);
    let inner = inner.map_err(condition_error)?;
    let holding = inner.iter().zip(forces).map(|(k, f)| k - f);
    let value: f64 = holding.zip(&with).map(|(r, w)| r * w).sum();
    let pull = forces_of(mesh, state.elastic, &with, &stopped).map_err(condition_error)?;
    Ok(Told {
        value,
        by_motion: pull.into_iter().map(|v| -v).collect(),
        with,
        remarks: vec![format!(
            "The force is that of support {} of the study on the part, along the way given.",
            i + 1
        )],
        ..Told::default()
    })
}

/// Factors this close, as a part of them, are followed as one.
const SAME: f64 = 0.01;

/// The factor of buckling number `number` of the part in `state`.
pub(super) fn factor(
    state: &State,
    problem: &Problem,
    warmth: (f64, Vec<f64>),
    number: usize,
    options: &SolveOptions,
) -> Result<Told, AnalysisError> {
    let growing = [Prestress {
        displacement: state.displacement.to_vec(),
        free_strain: warmth.0,
        uneven_strain: warmth.1,
        ..Prestress::default()
    }];
    let request = BucklingRequest {
        growing: &growing,
        positive: number + 1,
        ..BucklingRequest::default()
    };
    let subject = Subject::One {
        mesh: state.mesh,
        problem,
    };
    let found = buckling(subject, &request, options).map_err(|e| {
        crate::structure::loaded_error(e, "the state under the loads is not stable")
    })?;
    let modes: Vec<_> = found.modes.iter().filter(|m| m.factor > 0.0).collect();
    let own = modes
        .get(number - 1)
        .ok_or_else(|| refuse("these loads do not make it buckle in so many ways"))?;
    let alike: Vec<_> = (modes.iter())
        .filter(|m| (m.factor / own.factor - 1.0).abs() < SAME)
        .collect();
    let mut out = Told {
        by_motion: vec![0.0; state.displacement.len()],
        by_place: vec![[0.0; 3]; state.mesh.nodes.len()],
        ..Told::default()
    };
    let part = 1.0 / alike.len() as f64;
    for m in &alike {
        out.value += part * m.factor;
        let by = load_factor(state, m.factor, &m.shape, options.stopped);
        let by = by.map_err(condition_error)?;
        (out.by_motion.iter_mut().zip(by.by_motion)).for_each(|(a, b)| *a += part * b);
        for (a, b) in out.by_place.iter_mut().zip(by.by_place) {
            (0..3).for_each(|k| a[k] += part * b[k]);
        }
    }
    out.remarks.push(match alike.len() {
        1 => "The loads and warmth of the study all grow with the factor.".into(),
        n => format!(
            "{n} ways of buckling have nearly one factor: their mean was followed, for none of \
             them has a change of its own."
        ),
    });
    Ok(out)
}
