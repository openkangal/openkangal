// SPDX-License-Identifier: AGPL-3.0-or-later
//! A held structure followed step by step together with what pushes it, such as a flow
//! (docs/design/flow-structure.md).

use super::check::{check, check_loads, density, refuse};
use super::linear::{can_open, loaded_error, moves, options, settled, Linear};
use super::loads::body_loads;
use super::strained::{strained_bodies, stress_of, Strained};
use super::{Load, Structure};
use crate::frequency::TONNE_PER_MM3;
use crate::{AnalysisError, Meshed, Watch};
use kangal_fe::loaded::{Marching, Weights};
use kangal_field::Mesh;

const UNSTABLE: &str = "it is not stable";

pub(crate) struct Stepped<'a> {
    marching: Marching<'a>,
    /// The loads that act all the time, on the nodes.
    steady: Vec<f64>,
    bodies: Vec<Strained>,
}

/// Hands `run` the `structure` under its steady `loads`, at rest.
pub(crate) fn stepped<T>(
    structure: &Structure,
    meshed: &[&Meshed],
    loads: &[Load],
    watch: &mut Watch,
    notes: &mut Vec<String>,
    run: &mut dyn FnMut(&mut Stepped, &mut Watch, &mut Vec<String>) -> Result<T, AnalysisError>,
) -> Result<T, AnalysisError> {
    check(structure)?;
    check_loads(structure, loads)?;
    if moves(structure) {
        return Err(refuse(
            "a restraint moves its faces: over time a flow bends only parts that are held at rest"
                .into(),
        ));
    }
    let warm = |l: &Load| matches!(l, Load::Heat { .. } | Load::Warmed { .. });
    if loads.iter().any(warm) {
        return Err(refuse(
            "warming is not computed over time with a flow: leave it out".into(),
        ));
    }
    let held = match can_open(structure) {
        true => settled(structure, None, notes),
        false => structure.clone(),
    };
    let densities: Vec<f64> = (structure.bodies.iter())
        .map(|b| density(b, "its motion").map(|d| d * TONNE_PER_MM3))
        .collect::<Result<_, _>>()?;
    let meshes: Vec<Mesh> = meshed.iter().map(|m| (*m.mesh).clone()).collect();
    let own = body_loads(structure, &meshes, loads)?;
    drop(meshes);
    let steady: Vec<f64> = own.into_iter().flat_map(|l| l.forces).collect();
    let linear = Linear::new(&held, meshed)?;
    let stopped = watch.stopped;
    let made = Marching::new(linear.subject(), &densities, &steady, options(&stopped));
    let mut own = Stepped {
        marching: made.map_err(|e| loaded_error(e, UNSTABLE))?,
        steady,
        bodies: strained_bodies(structure, meshed)?,
    };
    run(&mut own, watch, notes)
}

impl Stepped<'_> {
    /// Displacements of the nodes, three each, mm.
    pub fn now(&self) -> Vec<f64> {
        self.marching.now()
    }

    pub fn expected(&self, step: f64) -> Vec<f64> {
        self.marching.expected(step)
    }

    /// Where the nodes would come to rest under `push`, N, and the steady loads.
    pub fn at_rest(&self, push: &[f64]) -> Result<Vec<f64>, AnalysisError> {
        let found = self.marching.at_rest(&self.with_steady(push));
        found.map_err(|e| loaded_error(e, UNSTABLE))
    }

    /// Where the nodes are after the next step under `push`; see [`Marching::attempt`].
    pub fn attempt(&mut self, w: Weights, push: &[f64]) -> Result<Vec<f64>, AnalysisError> {
        let all = self.with_steady(push);
        let found = self.marching.attempt(w, &all);
        found.map_err(|e| loaded_error(e, UNSTABLE))
    }

    fn with_steady(&self, push: &[f64]) -> Vec<f64> {
        self.steady.iter().zip(push).map(|(a, b)| a + b).collect()
    }

    pub fn accept(&mut self) {
        self.marching.accept();
    }

    /// kg.
    pub fn mass(&self) -> f64 {
        1000.0 * self.marching.total()
    }

    /// The stress at the nodes for a displacement of them, six numbers each, MPa.
    pub fn stress(&self, u: &[f64], watch: &Watch) -> Result<Vec<[f64; 6]>, AnalysisError> {
        let all = stress_of(&self.bodies, u, watch)?;
        let six = |s: &[f64]| [s[0], s[1], s[2], s[3], s[4], s[5]];
        Ok(all.chunks_exact(6).map(six).collect())
    }
}
