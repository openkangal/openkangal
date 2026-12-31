// SPDX-License-Identifier: AGPL-3.0-or-later
//! Solve, estimate, remesh, until the error is small enough or a limit is
//! met. The solver, the estimate and the mesher are closures, so the driver
//! serves any kind of study and any mesher.
//!
//! Design: `docs/design/error-estimate.md`.

use super::trend::{behaviour, extrapolate, Behaviour, Extrapolation, Watched};

/// When to stop.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limits {
    /// Wanted error, percent of the energy norm.
    pub target_percent: f64,
    /// Solutions made even when the first is good enough. Three are needed
    /// to tell a value that settles from one that grows without limit.
    pub min_steps: usize,
    pub max_steps: usize,
    /// A mesh with more nodes is not solved.
    pub max_nodes: usize,
    /// The watched value counts as settled when a refinement changes it by
    /// at most this many percent.
    pub value_percent: f64,
    /// Go on after the target error until the watched value has settled or
    /// is known to have no limit.
    pub settle_value: bool,
}

impl Limits {
    pub fn new(target_percent: f64, max_nodes: usize) -> Limits {
        Limits {
            target_percent,
            min_steps: 3,
            max_steps: 6,
            max_nodes,
            value_percent: 2.0,
            settle_value: false,
        }
    }
}

/// What the estimate says about one solution.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reading {
    pub elements: usize,
    pub error_percent: f64,
    pub watched: Watched,
}

/// The record of one step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Step {
    pub nodes: usize,
    pub reading: Reading,
}

/// Why the driver stopped.
#[derive(Clone, Debug, PartialEq)]
pub enum Stop<E> {
    /// The target is met. The watched value may still have no limit: see
    /// [`Outcome::behaviour`].
    TargetReached,
    StepLimit,
    /// The next mesh had this many nodes.
    NodeLimit(usize),
    /// Refining no longer changes the mesh or the error (the smallest size
    /// is reached).
    NoProgress,
    Cancelled,
    /// The estimate gave something that is no number.
    NotFinite,
    /// The solver, the estimate or the mesher failed.
    Failed(E),
}

/// Mesh, solution and estimate of the last finished step.
#[derive(Clone, Debug)]
pub struct Finished<M, S, T> {
    pub mesh: M,
    pub solution: S,
    pub estimate: T,
}

/// Everything the driver found out. The steps finished before a stop, a
/// failure or Cancel are always kept.
#[derive(Clone, Debug)]
pub struct Outcome<M, S, T, E> {
    pub steps: Vec<Step>,
    pub stop: Stop<E>,
    /// What the watched value did.
    pub behaviour: Behaviour,
    /// The watched value on an infinitely fine mesh, when the steps allow.
    pub extrapolated: Option<Extrapolation>,
    pub last: Option<Finished<M, S, T>>,
}

impl<M, S, T, E> Outcome<M, S, T, E> {
    /// The target error is met and the watched value has settled. Never true
    /// for a value that grows without limit.
    pub fn converged(&self) -> bool {
        matches!(self.stop, Stop::TargetReached) && self.behaviour == Behaviour::Settled
    }
}

/// Refine from the mesh `first`.
///
/// - `count`: the nodes of a mesh;
/// - `solve`: the solution on a mesh;
/// - `estimate`: the reading of a solution, and whatever `remesh` needs of it
///   (usually an [`super::ErrorEstimate`]);
/// - `remesh`: a new mesh for the wanted error in percent (usually through
///   [`super::plan_sizes`]);
/// - `cancelled`: asked between the stages. An error a closure returns
///   because of the same Cancel counts as Cancel.
pub fn converge<M, S, T, E>(
    first: M,
    limits: &Limits,
    count: impl Fn(&M) -> usize,
    mut solve: impl FnMut(&M) -> Result<S, E>,
    mut estimate: impl FnMut(&M, &S) -> Result<(Reading, T), E>,
    mut remesh: impl FnMut(&M, &T, f64) -> Result<M, E>,
    cancelled: &dyn Fn() -> bool,
) -> Outcome<M, S, T, E> {
    let mut steps: Vec<Step> = Vec::new();
    let mut last = None;
    let mut mesh = first;
    let failed = |e: E| {
        if cancelled() {
            Stop::Cancelled
        } else {
            Stop::Failed(e)
        }
    };
    let stop = loop {
        if cancelled() {
            break Stop::Cancelled;
        }
        if steps.len() >= limits.max_steps {
            break Stop::StepLimit;
        }
        let nodes = count(&mesh);
        if nodes > limits.max_nodes {
            break Stop::NodeLimit(nodes);
        }
        let solution = match solve(&mesh) {
            Ok(s) => s,
            Err(e) => break failed(e),
        };
        if cancelled() {
            break Stop::Cancelled;
        }
        let (reading, found) = match estimate(&mesh, &solution) {
            Ok(r) => r,
            Err(e) => break failed(e),
        };
        if !reading.error_percent.is_finite() || !reading.watched.value.is_finite() {
            break Stop::NotFinite;
        }
        let before = steps.last().copied();
        steps.push(Step { nodes, reading });
        let error = reading.error_percent;
        let kept = last.insert(Finished {
            mesh,
            solution,
            estimate: found,
        });

        let good = error <= limits.target_percent;
        let value = behaviour(&values(&steps), limits.value_percent);
        let value_known = matches!(value, Behaviour::Settled | Behaviour::Unbounded { .. });
        let enough = steps.len() >= limits.min_steps.min(limits.max_steps);
        if good && enough && (value_known || !limits.settle_value) {
            break Stop::TargetReached;
        }
        if steps.len() >= limits.max_steps {
            break Stop::StepLimit;
        }
        if before.is_some_and(|b| {
            nodes as f64 <= 1.02 * b.nodes as f64 && error >= 0.98 * b.reading.error_percent
        }) {
            break if good {
                Stop::TargetReached
            } else {
                Stop::NoProgress
            };
        }
        if cancelled() {
            break Stop::Cancelled;
        }
        // Past the target, further steps only serve to judge the value.
        let goal = if good {
            (0.6 * error).max(f64::MIN_POSITIVE)
        } else {
            limits.target_percent
        };
        mesh = match remesh(&kept.mesh, &kept.estimate, goal) {
            Ok(m) => m,
            Err(e) => break failed(e),
        };
    };
    let values = values(&steps);
    Outcome {
        behaviour: behaviour(&values, limits.value_percent),
        extrapolated: extrapolate(&values),
        steps,
        stop,
        last,
    }
}

fn values(steps: &[Step]) -> Vec<(usize, Watched)> {
    steps.iter().map(|s| (s.nodes, s.reading.watched)).collect()
}
