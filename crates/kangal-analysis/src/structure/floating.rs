// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bodies the restraints leave free to move as one
//! (docs/design/free-parts.md): the loads accelerate them, and their inertia
//! balances the loads.
//!
//! Each free motion gets the acceleration at which the loads and the inertia
//! of all masses do no work along it. That inertia is a weight and a gain of
//! turning, loads like any other. What is left does not strain the bodies as
//! a whole; as many freedoms of nodes as there are free motions are held to
//! have one solution, and carry nothing. The displacements are then told
//! without the motion as one.
//!
//! Or weak springs hold the bodies, for loads that balance each other.

use super::check::{density, refuse};
use super::loads::body_loads;
use super::loose::{freedom_pinned, motions_as_one, Frame, Freedom, Rigid};
use super::{Load, Structure};
use crate::compute::{condition_error, vectors};
use crate::AnalysisError;
use glam::DVec3;
use kangal_fe::coupling::{BodySolution, Model};
use kangal_field::Mesh;

/// What becomes of the motions the restraints leave free.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Floating {
    /// Such a structure is refused.
    #[default]
    Refused,
    /// Its inertia balances the loads.
    Inertia,
    /// Weak springs hold it; loads that do not balance are refused.
    WeakSprings,
}

/// A freedom that is held because nothing else holds the bodies: a place on
/// the first one and a direction.
pub(super) type Pin = (DVec3, DVec3);

/// Below this part of the first one a choice blocks nothing new.
const BLOCKS: f64 = 1e-4;

/// As many of the freedoms of `places` as there are `motions`, chosen so that
/// together they stop them all: the number of the place, and the direction.
fn pins(
    frame: &Frame,
    motions: &[Rigid],
    places: &[DVec3],
) -> Result<Vec<(usize, DVec3)>, AnalysisError> {
    // How far each motion moves each freedom, less what is stopped already.
    let row = |p: DVec3, axis: DVec3| -> Vec<f64> {
        motions.iter().map(|m| m.at(frame, p).dot(axis)).collect()
    };
    let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
    let mut stopped: Vec<Vec<f64>> = Vec::with_capacity(motions.len());
    let mut out = Vec::with_capacity(motions.len());
    let mut first = 0.0;
    for _ in motions {
        let mut best: Option<(f64, usize, DVec3, Vec<f64>)> = None;
        for (i, &p) in places.iter().enumerate() {
            for axis in DVec3::AXES {
                let mut own = row(p, axis);
                for s in &stopped {
                    let part = dot(&own, s);
                    own.iter_mut().zip(s).for_each(|(a, b)| *a -= part * b);
                }
                let size = dot(&own, &own).sqrt();
                if best.as_ref().is_none_or(|b| size > b.0 * (1.0 + 1e-9)) {
                    best = Some((size, i, axis, own));
                }
            }
        }
        let (size, i, axis, own) = best.ok_or(AnalysisError::BadInput("there is no body"))?;
        if stopped.is_empty() {
            first = size;
        }
        if !(size > BLOCKS * first) {
            return Err(refuse(
                "the first body has no extent that could stop its motions".into(),
            ));
        }
        stopped.push(own.iter().map(|v| v / size).collect());
        out.push((i, axis));
    }
    Ok(out)
}

/// What can still move in `structure` once its motions as one are taken care
/// of, on the geometry alone.
pub(super) fn freedom_of(structure: &Structure) -> Result<Freedom, AnalysisError> {
    if structure.floating == Floating::Refused {
        return super::loose::freedom(structure);
    }
    let tess = kangal_geom::tess::tessellate(structure.bodies[0].solid);
    let places: Vec<DVec3> = tess.tris.iter().flat_map(|t| t.p).collect();
    let (frame, motions) = motions_as_one(structure);
    let pinned = pins(&frame, &motions, &places)?;
    let pinned: Vec<Pin> = pinned.iter().map(|(i, d)| (places[*i], *d)).collect();
    freedom_pinned(structure, &pinned)
}

/// How the inertia of the bodies balances their loads.
#[derive(Clone, Debug)]
pub(super) struct Balance {
    frame: Frame,
    motions: Vec<Rigid>,
    /// Of each motion the forces of the inertia at the acceleration 1, body
    /// after body; empty for weak springs.
    inertia: Vec<Vec<f64>>,
    /// The nodes of the first body held, and along what.
    held: Vec<(u32, DVec3)>,
    /// The inertia at the acceleration found, as loads.
    pub loads: Vec<Load>,
    /// Its sum, N.
    pub force: DVec3,
    /// How fast the bodies gain speed at their centre of mass, mm/s², where
    /// that is, and how fast they gain turning, rad/s².
    gains: [DVec3; 3],
}

/// `motion` at the acceleration `by` as the loads its inertia makes.
fn inertia_of(frame: &Frame, motion: &Rigid, by: f64) -> Vec<Load> {
    let mut out = vec![Load::Gravity {
        pull: -by * motion.shift,
    }];
    let turn = by / frame.radius * motion.turn;
    if let Some(direction) = turn.try_normalize() {
        out.push(Load::Spin {
            point: frame.centre,
            direction,
            speed: 0.0,
            spin_up: turn.length(),
        });
    }
    out
}

/// The solution of a small set of equations, by elimination.
fn solve(mut a: Vec<Vec<f64>>, mut b: Vec<f64>) -> Option<Vec<f64>> {
    let n = b.len();
    for k in 0..n {
        let p = (k..n).max_by(|&i, &j| a[i][k].abs().total_cmp(&a[j][k].abs()))?;
        a.swap(k, p);
        b.swap(k, p);
        if !(a[k][k].abs() > 0.0) {
            return None;
        }
        for i in k + 1..n {
            let f = a[i][k] / a[k][k];
            let (above, below) = a.split_at_mut(i);
            below[0][k..]
                .iter_mut()
                .zip(&above[k][k..])
                .for_each(|(x, y)| *x -= f * y);
            b[i] -= f * b[k];
        }
    }
    for k in (0..n).rev() {
        let known: f64 = (k + 1..n).map(|j| a[k][j] * b[j]).sum();
        b[k] = (b[k] - known) / a[k][k];
    }
    Some(b)
}

impl Balance {
    /// `None` when the restraints hold the bodies, or something that floats
    /// is refused.
    pub fn of(
        structure: &Structure,
        meshes: &[Mesh],
        loads: &[Load],
    ) -> Result<Option<Balance>, AnalysisError> {
        if structure.floating == Floating::Refused {
            return Ok(None);
        }
        let (frame, motions) = motions_as_one(structure);
        if motions.is_empty() {
            return Ok(None);
        }
        let places: Vec<DVec3> = meshes[0].nodes.iter().map(|p| DVec3::from(*p)).collect();
        let held = pins(&frame, &motions, &places)?;
        let mut out = Balance {
            frame,
            motions,
            inertia: Vec::new(),
            held: held.into_iter().map(|(n, d)| (n as u32, d)).collect(),
            loads: Vec::new(),
            force: DVec3::ZERO,
            gains: [DVec3::ZERO; 3],
        };
        if structure.floating == Floating::Inertia {
            out.accelerate(structure, meshes, loads)?;
        }
        Ok(Some(out))
    }

    fn accelerate(
        &mut self,
        structure: &Structure,
        meshes: &[Mesh],
        loads: &[Load],
    ) -> Result<(), AnalysisError> {
        for body in &structure.bodies {
            density(body, "its inertia")?;
        }
        let forces = |loads: &[Load]| -> Result<Vec<f64>, AnalysisError> {
            let own = body_loads(structure, meshes, loads)?;
            Ok(own.into_iter().flat_map(|l| l.forces).collect())
        };
        let given = forces(loads)?;
        let each = self.motions.iter();
        let each = each.map(|m| forces(&inertia_of(&self.frame, m, 1.0)));
        self.inertia = each.collect::<Result<_, _>>()?;
        let against: Vec<f64> = self.works(meshes, &given).iter().map(|w| -w).collect();
        let found = solve(self.masses(meshes), against);
        let found = found.filter(|a| a.iter().all(|a| a.is_finite()));
        let found = found.ok_or_else(|| refuse("the bodies have no mass to balance".into()))?;

        let mut whole = Rigid::default();
        for (m, by) in self.motions.iter().zip(&found) {
            whole.shift += *by * m.shift;
            whole.turn += *by * m.turn;
        }
        self.loads = inertia_of(&self.frame, &whole, 1.0);
        for (own, by) in self.inertia.iter().zip(&found) {
            self.force += *by * vectors(own).into_iter().sum::<DVec3>();
        }
        let weight = vectors(&forces(&[Load::Gravity { pull: DVec3::X }])?);
        let places = meshes.iter().flat_map(|m| &m.nodes);
        let (mut mass, mut centre) = (0.0, DVec3::ZERO);
        for (p, f) in places.zip(weight) {
            mass += f.x;
            centre += f.x * DVec3::from(*p);
        }
        centre /= mass;
        self.gains = [
            whole.at(&self.frame, centre),
            centre,
            whole.turn / self.frame.radius,
        ];
        Ok(())
    }

    /// The work of `forces` on all nodes along each motion.
    fn works(&self, meshes: &[Mesh], forces: &[f64]) -> Vec<f64> {
        let of = |m: &Rigid| {
            let places = meshes.iter().flat_map(|m| &m.nodes);
            let both = places.zip(forces.chunks_exact(3));
            both.map(|(p, f)| m.at(&self.frame, DVec3::from(*p)).dot(DVec3::from_slice(f)))
                .sum::<f64>()
        };
        self.motions.iter().map(of).collect()
    }

    /// Of each motion (row) the work of the inertia of each (column).
    fn masses(&self, meshes: &[Mesh]) -> Vec<Vec<f64>> {
        let columns: Vec<Vec<f64>> = (self.inertia.iter())
            .map(|f| self.works(meshes, f))
            .collect();
        let row = |i: usize| columns.iter().map(|c| c[i]).collect();
        (0..self.motions.len()).map(row).collect()
    }

    /// Holds the bodies in `model` where nothing else does.
    pub fn hold(&self, floating: Floating, model: &mut Model) -> Result<(), AnalysisError> {
        if floating == Floating::WeakSprings {
            model.bodies.iter_mut().for_each(|b| b.floats = true);
            return Ok(());
        }
        let supports = &mut model.bodies[0].supports;
        for (node, along) in &self.held {
            (supports.hold(*node, (*along).into(), 0.0)).map_err(condition_error)?;
        }
        Ok(())
    }

    /// Takes the motion as one out of the displacements: what is left moves no
    /// mass along it.
    pub fn settle(&self, bodies: &mut [BodySolution]) {
        if self.inertia.is_empty() {
            return;
        }
        let meshes: Vec<Mesh> = bodies.iter().map(|b| b.mesh.clone()).collect();
        let u = |b: &BodySolution| b.solution.displacement.clone();
        let all: Vec<f64> = bodies.iter().flat_map(u).collect();
        let along = |own: &Vec<f64>| own.iter().zip(&all).map(|(f, u)| f * u).sum::<f64>();
        let moved: Vec<f64> = self.inertia.iter().map(along).collect();
        // The masses are the same either way round.
        let Some(back) = solve(self.masses(&meshes), moved) else {
            return;
        };
        for (body, mesh) in bodies.iter_mut().zip(&meshes) {
            let nodes = body.solution.displacement.chunks_exact_mut(3);
            for (u, p) in nodes.zip(&mesh.nodes) {
                for (m, by) in self.motions.iter().zip(&back) {
                    let d = *by * m.at(&self.frame, DVec3::from(*p));
                    (0..3).for_each(|k| u[k] -= d[k]);
                }
            }
        }
    }

    /// What the user should know.
    pub fn note(&self) -> String {
        if self.inertia.is_empty() {
            return "Nothing holds the bodies as a whole: weak springs keep them in place, and \
                    the displacements are counted from there"
                .into();
        }
        let [gain, centre, turning] = self.gains;
        let three = |v: DVec3, digits: usize| {
            // Without a minus before zero.
            let by = 10f64.powi(digits as i32);
            let [x, y, z] = v.to_array().map(|x| (by * x).round() / by + 0.0);
            format!("({x:.digits$}, {y:.digits$}, {z:.digits$})")
        };
        format!(
            "The inertia of the bodies balances the loads: their centre of mass at {} mm gains \
             {} m/s², and they gain {} rad/s² of turning. The displacements are told without \
             this motion",
            three(centre, 2),
            three(gain / 1000.0, 3),
            three(turning, 3)
        )
    }
}

/// `loads` with the inertia that balances them, when nothing holds the bodies.
pub(super) fn with_inertia(
    structure: &Structure,
    meshes: &[Mesh],
    loads: &[Load],
) -> Result<(Vec<Load>, Option<Balance>), AnalysisError> {
    let balance = Balance::of(structure, meshes, loads)?;
    let mut all = loads.to_vec();
    all.extend(balance.iter().flat_map(|b| b.loads.iter().cloned()));
    Ok((all, balance))
}

#[cfg(test)]
#[path = "floating_tests.rs"]
mod tests;
