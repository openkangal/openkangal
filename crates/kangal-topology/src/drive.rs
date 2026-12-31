// SPDX-License-Identifier: AGPL-3.0-or-later
//! Loads that come from the material itself: its weight, and what turning or
//! being accelerated does to it (docs/design/topology-optimisation.md, "Own
//! weight"). A voxel pulls on its eight corners with an eighth each, in
//! proportion to its density, so the load changes with the shape. No second
//! solution is needed for its derivatives (Bruyneel and Duysinx, "Note on
//! topology optimization of continuum structures including self-weight",
//! 2005).

use crate::elastic::{Displacements, Force, Solver};
use crate::problem::{Cell, Load, Problem};
use glam::DVec3;

/// What accelerates the material, seen from it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Drive {
    /// The mass of full material, t/mm³.
    pub per_volume: f64,
    /// The pull everywhere, mm/s².
    pub even: DVec3,
    /// Turning about a line through `about`: the speed and its gain as
    /// vectors along the line, rad/s and rad/s².
    pub about: DVec3,
    pub speed: DVec3,
    pub gain: DVec3,
}

impl Drive {
    /// Everything falls with `pull`.
    pub fn weight(per_volume: f64, pull: DVec3) -> Drive {
        Drive {
            per_volume,
            even: pull,
            ..Drive::default()
        }
    }

    /// The force on full material at `p`, N/mm³.
    pub fn at(&self, p: DVec3) -> DVec3 {
        let arm = p - self.about;
        let pull = self.even - self.speed.cross(self.speed.cross(arm)) - self.gain.cross(arm);
        self.per_volume * pull
    }

    pub(crate) fn is_sound(&self) -> bool {
        let vectors = [self.even, self.about, self.speed, self.gain];
        self.per_volume.is_finite()
            && self.per_volume > 0.0
            && vectors.iter().all(|v| v.is_finite())
    }
}

/// The force a full voxel `e` puts on each of its corners, N.
fn on_corner(problem: &Problem, load: &Load, e: usize) -> DVec3 {
    let frame = &problem.model.frame;
    let p = frame.centre(frame.cube(e));
    let all: DVec3 = load.own.iter().map(|d| d.at(p)).sum();
    all * (0.125 * frame.cell_volume())
}

impl Problem {
    /// Does the material itself load some case?
    pub fn weighs(&self) -> bool {
        self.loads.iter().any(|l| !l.own.is_empty())
    }

    /// All that acts in load case `load` on a part of these densities.
    pub fn force_on(&self, load: &Load, density: &[f32]) -> Force {
        if load.own.is_empty() {
            return load.force.clone();
        }
        let mut nodes = vec![DVec3::ZERO; self.model.node_count()];
        for (e, d) in density.iter().enumerate() {
            if *d <= 0.0 || self.cells[e] == Cell::Empty {
                continue;
            }
            let own = on_corner(self, load, e) * f64::from(*d);
            for n in self.model.corner_nodes(e) {
                nodes[n] += own;
            }
        }
        for (n, f) in &load.force.on {
            nodes[*n] += *f;
        }
        let on = nodes.into_iter().enumerate();
        Force {
            on: on.filter(|(_, f)| *f != DVec3::ZERO).collect(),
        }
    }
}

/// What the load of each voxel does on the way `u`, for one more of its
/// density: `factor · u · ∂f/∂d`.
pub(crate) fn work_of_own(
    problem: &Problem,
    solver: &Solver,
    load: &Load,
    u: &Displacements,
    factor: f64,
) -> Vec<f32> {
    let of = |(e, c): (usize, &Cell)| {
        if *c == Cell::Empty {
            return 0.0;
        }
        let way: DVec3 = (problem.model.corner_nodes(e).iter())
            .map(|n| solver.at_node(u, *n))
            .sum();
        (factor * on_corner(problem, load, e).dot(way)) as f32
    };
    problem.cells.iter().enumerate().map(of).collect()
}
