// SPDX-License-Identifier: AGPL-3.0-or-later
//! A flow over time whose walls move through the cells (docs/design/flow-structure.md).
//!
//! For each step in time the caller makes the cells anew where the walls then are; most of
//! them stay what they were. The earlier flow is carried onto them (`kept.rs`), the walls
//! push the fluid with the velocity they have, and as much leaves through the openings as
//! the room shrinks by (`volumes.rs`). A step may be tried several times with other
//! velocities before it is taken: so a structure and the flow around it find the motion
//! that suits both.
//!
//! One fluid of even density, without heat.

mod agree;
mod kept;
mod volumes;
mod walls;

pub use agree::Agreement;
pub use volumes::{DrawnSweep, Sweeps, Swept, Volumes};
pub use walls::{Framed, Pose, Posed};

use crate::parallel;
use crate::scheme::Cells;
use crate::solve::{check, mean_flow, weights, Meets, Past, Solver, State};
use crate::{Case, Flow, FlowError, Heat, Mesh, Options, Place, Start, Swells, Turbulence, Watch};
use glam::DVec3;
use kept::Kept;
use std::sync::Arc;
use volumes::{sticks, volume, Rooms};

/// What a step that was tried leaves behind.
struct Tried {
    mesh: Arc<Mesh>,
    /// The earlier steps on its cells.
    past: Vec<Kept>,
    state: Option<State>,
    turbulent: Option<[Vec<f64>; 2]>,
    now: Option<Kept>,
    swept: Option<Swept>,
    /// Through the openings, m³/s.
    passes: f64,
}

/// A flow followed step by step while its walls move.
pub struct MovingFlow {
    case: Case,
    options: Options,
    step: f64,
    /// The last steps taken, the newest first, with the volume the fluid had.
    past: Vec<(Kept, f64)>,
    tried: Option<Tried>,
    /// The largest forces and flows so far, against which a step is judged.
    measures: Option<[Vec<f64>; 2]>,
    volumes: Volumes,
    /// The most that has passed in a step, m³/s.
    passed: f64,
    taken: usize,
}

impl MovingFlow {
    /// `mesh`: where the walls stand at the beginning; `start`: the flow then, `None` at
    /// rest. `options.rounds` and `options.tolerance` hold for each try of a step of `step` s.
    pub fn new(
        mesh: Arc<Mesh>,
        case: Case,
        options: Options,
        step: f64,
        start: Option<Start>,
    ) -> Result<MovingFlow, FlowError> {
        let simple = case.heat == Heat::None
            && case.burning.is_none()
            && case.substance.is_none()
            && case.gases.is_none()
            && !case.age
            && case.others.is_empty()
            && case.changes.swells == Swells::No
            && case.changes.shear.is_none()
            && mesh.sector.is_none();
        if !simple {
            return Err(FlowError::BadInput(
                "walls that move in a flow with heat, a flame, a carried substance, several fluids \
                 or a viscosity that follows the shear",
            ));
        }
        if matches!(case.turbulence, Turbulence::Followed(_)) {
            return Err(FlowError::BadInput(
                "eddies that are followed where walls move",
            ));
        }
        if case.turbulence == Turbulence::Stresses {
            return Err(FlowError::BadInput(
                "one equation for each stress where walls move: they are not brought from cells to cells",
            ));
        }
        if case.corrections.onset != crate::Onset::Everywhere {
            return Err(FlowError::BadInput(
                "where layers turn turbulent on walls that move",
            ));
        }
        if !(step > 0.0 && step.is_finite()) {
            return Err(FlowError::BadInput("the step in time"));
        }
        check(&mesh, &on(&case, &mesh), &options)?;
        let start = start.unwrap_or_default();
        let n = mesh.fluid;
        let turbulent = [start.k, start.omega];
        let first = Kept {
            u: match start.velocity.len() == n {
                true => start.velocity,
                false => vec![DVec3::ZERO; n],
            },
            p: match start.pressure.len() == n {
                true => start.pressure,
                false => vec![0.0; n],
            },
            turn: Vec::new(),
            beyond: vec![0.0; mesh.faces.len()],
            turbulent: (turbulent.iter().all(|t| t.len() == n)).then_some(turbulent),
            mesh: mesh.clone(),
        };
        Ok(MovingFlow {
            case,
            options: Options {
                start: None,
                time: None,
                ..options
            },
            step,
            past: vec![(first, volume(&mesh))],
            tried: None,
            measures: None,
            volumes: Volumes::default(),
            passed: 0.0,
            taken: 0,
        })
    }

    /// How much the new value and the last two weigh in a rate, 1/s, in the step that comes:
    /// a velocity is the first times where a wall is, less the others times where it was.
    /// Whoever moves the walls takes the same.
    pub fn weights(&self) -> (f64, [f64; 2]) {
        weights(self.past.len(), self.step, self.step)
    }

    /// Steps taken.
    pub fn taken(&self) -> usize {
        self.taken
    }

    pub fn volumes(&self) -> Volumes {
        self.volumes
    }

    /// Computes the next step on `mesh`, with walls that move as `velocity` says at places
    /// of the mesh, m/s. On the mesh of the last try it goes on from there.
    pub fn attempt(
        &mut self,
        mesh: &Arc<Mesh>,
        velocity: &(dyn Fn(Place, DVec3) -> DVec3 + Sync),
        how: Sweeps,
        watch: &mut Watch,
    ) -> Result<Flow, FlowError> {
        let mut tried = match self.tried.take() {
            Some(t) if Arc::ptr_eq(&t.mesh, mesh) => t,
            _ => Tried {
                mesh: mesh.clone(),
                past: self.past.iter().map(|p| p.0.onto(mesh)).collect(),
                state: None,
                turbulent: None,
                now: None,
                swept: None,
                passes: 0.0,
            },
        };
        let case = on(&self.case, mesh);
        let last = &tried.past[0];
        let turbulent = tried.turbulent.take().or_else(|| last.turbulent.clone());
        let [k, omega] = turbulent.unwrap_or_default();
        let start = Start {
            velocity: last.u.clone(),
            pressure: last.p.clone(),
            k,
            omega,
            ..Start::default()
        };
        let options = Options {
            start: Some(start),
            ..self.options.clone()
        };
        let mut solver = Solver::new(mesh, &case, options)?;
        if let Some(state) = tried.state.take() {
            solver.state = state;
        }
        let told = parallel::collect(mesh.bounds.len(), 100, |i| {
            let place = mesh.bounds[i].place;
            sticks(&solver.edges.meets[i], place)
                .then(|| velocity(place, mesh.bound_centre(&mesh.bounds[i])))
        });
        if !told.iter().flatten().all(|v| v.is_finite()) {
            return Err(FlowError::BadInput("the velocity of a wall"));
        }
        let grows = self.grows(mesh);
        let rooms = Rooms::new(mesh, &solver.edges);
        let swept = Swept::new((&solver.cells, &rooms), told, grows, (how, self.step));
        rooms.ways_out(mesh, &solver.edges, &swept.by)?;
        push(&mut solver, &swept);
        if let Some([acting, passing]) = &self.measures {
            solver.acting.clone_from(acting);
            solver.passing.clone_from(passing);
        }
        let density = self.case.fluid.density;
        if let Some(t) = &mut solver.stirred {
            for old in tried.past.iter().rev() {
                if let Some(values) = &old.turbulent {
                    t.model.remember_as(values.clone(), &solver.medium.density);
                }
            }
        }
        let past = Past {
            states: tried.past.iter().map(|k| k.before(density)).collect(),
            step: self.step,
            before: self.step,
        };
        solver.one_step(&past, watch)?;
        let mut out = solver.outcome();
        let (missing, passes) = missing(&out, swept.grows());
        // A part of the most so far: a valve that is shut lets nothing pass.
        let most = passes.max(self.passed);
        out.mass_error = if most > 0.0 { missing / most } else { 0.0 };
        tried.passes = passes;
        self.measures = Some([solver.acting.clone(), solver.passing.clone()]);
        tried.now = Some(kept(&solver, mesh, density));
        tried.turbulent = tried.now.as_ref().and_then(|n| n.turbulent.clone());
        tried.state = Some(solver.state);
        tried.swept = Some(swept);
        self.tried = Some(tried);
        Ok(out)
    }

    /// Takes the last try as the step.
    pub fn accept(&mut self) {
        let Some(tried) = self.tried.take() else {
            return;
        };
        if let (Some(now), Some(swept)) = (tried.now, &tried.swept) {
            self.volumes.add(swept);
            self.passed = self.passed.max(tried.passes);
            self.past.insert(0, (now, volume(&tried.mesh)));
            self.past.truncate(2);
            self.taken += 1;
        }
    }

    /// By how much the cells grow in the step to `mesh`, m³/s.
    fn grows(&self, mesh: &Mesh) -> f64 {
        let (new, old) = self.weights();
        let before: f64 = self.past.iter().zip(old).map(|(p, w)| p.1 * w).sum();
        volume(mesh) * new - before
    }
}

/// `case` without the walls that are not at the fluid just now, as those under a closed
/// valve.
fn on(case: &Case, mesh: &Mesh) -> Case {
    let there = mesh.places();
    let mut out = case.clone();
    let gone = |place: &Place| matches!(place, Place::Wall(_)) && !there.contains(place);
    out.conditions.retain(|(place, _)| !gone(place));
    out
}

/// Gives the walls of the solver their velocity.
fn push(solver: &mut Solver, swept: &Swept) {
    for (i, told) in swept.velocity.iter().enumerate() {
        let (Some(told), Meets::Wall(own)) = (told, solver.edges.meets[i]) else {
            continue;
        };
        let area = solver.cells.bounds[i].area;
        // Along the wall as told, across it what it sweeps.
        let unit = area.normalize();
        let across = unit * (swept.by[i] / area.length() - told.dot(unit));
        let v = own + *told + across;
        solver.edges.meets[i] = Meets::Wall(v);
        solver.state.u_at[i] = v;
        solver.state.flux_out[i] = solver.medium.density_at[i] * swept.by[i];
    }
    solver.zones.swept_by_walls(swept.by.clone());
    if let Some(t) = &mut solver.stirred {
        t.moves(&solver.edges);
    }
}

fn kept(solver: &Solver, mesh: &Arc<Mesh>, density: f64) -> Kept {
    let s = &solver.state;
    let cells: &Cells = &solver.cells;
    let turn = solver.slopes.velocity(cells, s);
    let mean = mean_flow(cells, &s.u, &turn);
    Kept {
        mesh: mesh.clone(),
        u: s.u.clone(),
        p: s.p.clone(),
        beyond: (s.flux.iter().zip(&mean))
            .map(|(f, m)| f / density - m)
            .collect(),
        turn,
        turbulent: (solver.stirred.as_ref()).map(|t| {
            let f = t.model.fields();
            [f.k, f.omega]
        }),
    }
}

/// What enters less what leaves less what the walls make room for, and all that passes.
fn missing(flow: &Flow, grows: f64) -> (f64, f64) {
    let net: f64 = flow.openings.iter().map(|o| o.volume_flow).sum();
    let all: f64 = flow.openings.iter().map(|o| o.volume_flow.abs()).sum();
    (net - grows, 0.5 * (all + grows.abs()))
}

#[cfg(test)]
#[path = "../moving_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../moving_round_tests.rs"]
mod round_tests;

#[cfg(test)]
#[path = "../moving_leaf_tests.rs"]
mod leaf_tests;
