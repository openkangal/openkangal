// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which cells one result cares for (docs/design/adjoint-flow.md, "Cells for one number").
//!
//! The settled flow and the weights of its balances are carried to cells half as large and
//! only looked at there. What the balances leave over, times the weights, is by how much the
//! result would change in those cells; and what a cell adds to the doubt of that is what it
//! counts for (D. A. Venditti, D. L. Darmofal, J. Comput. Phys. 164 (2000) 204).

use super::back::{Each, Seeds};
use super::settled::Settled;
use super::{Goal, Movable};
use crate::read::parents;
use crate::scheme::{Cells, Gradient};
use crate::solve::{Edges, Meets, Slopes, State, ZoneShares};
use crate::{build, Case, Fineness, FlowError, Marks, Mesh, Room, Walls, Watch};
use glam::{DMat3, DVec3};

/// The weights at the openings follow from the others; where fluid is drawn in they hang on
/// each other a little.
const ROUNDS: usize = 2;
/// So many of the cells are halved in a round: one in eight.
const ONE_IN: usize = 8;
/// What a halved cell becomes.
const PIECES: usize = 8;

/// What cells half as large would do to a result.
#[derive(Clone, Debug, PartialEq)]
pub struct Weighed {
    /// The result as it would be in them, about.
    pub mended: f64,
    /// By cell of the fluid what it counts for in the doubt of that, in the unit of the
    /// result.
    pub by_cell: Vec<f64>,
}

impl Weighed {
    /// The cells to halve, the worst first. `cubes`: `Region::cubes`; none is made smaller
    /// than `least`, m, and no more than `more` come on top.
    pub fn worst(&self, cubes: &[f64], least: f64, more: usize) -> Vec<usize> {
        let mut all: Vec<usize> = (0..self.by_cell.len())
            .filter(|c| self.by_cell[*c] > 0.0 && cubes[*c] > 1.5 * least)
            .collect();
        // The number breaks a tie, so that the same flow always asks for the same.
        all.sort_by(|a, b| {
            let more = self.by_cell[*b].total_cmp(&self.by_cell[*a]);
            more.then(a.cmp(b))
        });
        let most = self.by_cell.len().div_ceil(ONE_IN);
        all.truncate(most.min(more / (PIECES - 1)));
        all
    }

    /// The doubt of all cells together.
    pub fn doubt(&self) -> f64 {
        self.by_cell.iter().sum()
    }
}

impl Movable {
    /// The cells with every one of them halved, to look at a flow in and not to compute it:
    /// no more than `allowed`. `walls`, `room` and `fine` are those they were made with.
    pub fn halved(
        &self,
        walls: &dyn Walls,
        room: &Room,
        fine: &Fineness,
        allowed: usize,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Mesh, FlowError> {
        let (mesh, cubes) = (&self.region.mesh, &self.region.cubes);
        let half = |(at, cube): (&DVec3, &f64)| (*at, 0.5 * cube);
        let mut marks = fine.marks.points().to_vec();
        marks.extend(mesh.centre.iter().zip(cubes).map(half));
        let fine = Fineness {
            marks: Marks::new(marks),
            allowed,
            ..fine.clone()
        };
        Ok(build(walls, room, &fine, stopped)?.mesh)
    }
}

/// Values in the cells as straight lines through their middles, and how these bend.
struct Lines {
    u: Vec<DVec3>,
    p: Vec<f64>,
    turn: Vec<DMat3>,
    slope: Vec<DVec3>,
    /// How `turn` changes along x, y and z of its own steps, and how `slope` does.
    bends: [Vec<DMat3>; 3],
    curved: Vec<DMat3>,
}

impl Lines {
    /// `at`: the values on the boundary; those of the velocity count where it is known, those
    /// of the pressure at the openings where that is.
    fn new(of: &Settled, (u, u_at): (&[DVec3], Vec<DVec3>), (p, p_at): (&[f64], &[f64])) -> Lines {
        let cells = of.cells;
        let state = State {
            u: u.to_vec(),
            u_at,
            ..of.state.clone()
        };
        let turn = of.slopes.velocity(cells, &state);
        let slope = of.slopes.pressure(cells, p, p_at);
        // Of the slopes nothing is known at the boundary: they bend as the neighbours say.
        let count = cells.bounds.len();
        let (plain, none) = (
            Gradient::new(cells, vec![false; count]),
            vec![DVec3::ZERO; count],
        );
        let bends = [0, 1, 2].map(|k| {
            let along: Vec<DVec3> = turn.iter().map(|t| t.col(k)).collect();
            plain.of_vector(cells, &along, &none)
        });
        Lines {
            curved: plain.of_vector(cells, &slope, &none),
            p: p.to_vec(),
            u: state.u,
            turn,
            slope,
            bends,
        }
    }

    /// At a step from the middle of a cell: the values on the straight line, and how much
    /// more they are on the parabola.
    fn at(&self, cell: usize, way: DVec3) -> [(DVec3, f64); 2] {
        let turned = |k: usize| self.bends[k][cell] * way * way[k];
        let straight = (
            self.u[cell] + self.turn[cell] * way,
            self.p[cell] + self.slope[cell].dot(way),
        );
        let more = (
            (turned(0) + turned(1) + turned(2)) * 0.5,
            0.5 * way.dot(self.curved[cell] * way),
        );
        [straight, more]
    }

    /// The same in the cells of another mesh, each in the cell `from` says.
    fn carried(&self, own: &Mesh, new: &Mesh, from: &[u32]) -> [(Vec<DVec3>, Vec<f64>); 2] {
        let mut out: [(Vec<DVec3>, Vec<f64>); 2] = Default::default();
        for (c, at) in from.iter().zip(&new.centre) {
            let c = *c as usize;
            for (out, (u, p)) in out.iter_mut().zip(self.at(c, *at - own.centre[c])) {
                out.0.push(u);
                out.1.push(p);
            }
        }
        out
    }
}

/// The weights on the boundary: on a wall and at an inlet those with which the result does not
/// change with the pressure and the friction there; at an opening the one of what passes.
fn weights_at(of: &Settled, seeds: &Seeds, by: &Each) -> (Vec<DVec3>, Vec<f64>) {
    let velocity = |(i, c, s): (usize, usize, &crate::scheme::BoundShape)| {
        let pressed = s.unit * (seeds.p_at[i] / s.size);
        let shear = seeds.shear[i] / s.size;
        let own = by.u[c];
        match of.edges.meets[i] {
            Meets::Wall(_) | Meets::Velocity(_) => -pressed - shear + s.unit * shear.dot(s.unit),
            Meets::Slip => own - s.unit * own.dot(s.unit) - pressed,
            Meets::Pressure(_) | Meets::Open(_) => own,
        }
    };
    let mass = (of.cells.outer()).map(|(i, c, _)| by.p[c] + by.q[i]);
    (of.cells.outer().map(velocity).collect(), mass.collect())
}

/// `by`: the weights in the cells of `own`; `seeds`: of `goal` there; `new`: these cells, all
/// halved. Only of a laminar flow whose heat is not asked for.
pub(super) fn weigh(
    of: &Settled,
    (seeds, by): (&Seeds, &Each),
    (own, new): (&Mesh, &Mesh),
    walls: &dyn Walls,
    case: &Case,
    goal: &Goal,
    watch: &Watch,
) -> Result<Weighed, FlowError> {
    let from = parents(own, new, walls);
    let state = &of.state;
    let flow = Lines::new(of, (&state.u, state.u_at.clone()), (&state.p, &state.p_at));
    let (u_at, p_at) = weights_at(of, seeds, by);
    let weights = Lines::new(of, (&by.u, u_at), (&by.p, &p_at));
    let [flow, more] = flow.carried(own, new, &from);
    let [weights, heavier] = weights.carried(own, new, &from);
    if (watch.stopped)() {
        return Err(FlowError::Stopped);
    }

    let cells = Cells::fluid(new);
    let edges = Edges::new(new, &cells, case)?;
    let zones = ZoneShares::new(&cells, &case.zones);
    let slopes = Slopes::new(&cells, &edges);
    let parts = (&cells, &edges, &zones, &slopes);
    let halved = Settled::of_values(parts, case, of.straight, flow);
    let aim = goal.aim(&halved, &halved.shear(), None)?;
    let rest = halved.rest();
    let mut by = Each {
        u: weights.0,
        p: weights.1,
        ..Each::none(cells.count(), cells.bounds.len())
    };
    for _ in 0..ROUNDS {
        let left = halved.back(&by, Some(&aim.seeds)).0;
        by.q.iter_mut().zip(&left.q).for_each(|(q, l)| *q -= l);
    }
    if (watch.stopped)() {
        return Err(FlowError::Stopped);
    }
    let mut left = halved.back(&by, Some(&aim.seeds)).0;
    if !edges.any_free() {
        // The level of the pressure is free: no result hangs on it.
        let mean = left.p.iter().sum::<f64>() / left.p.len() as f64;
        left.p.iter_mut().for_each(|v| *v -= mean);
    }
    let mut out = Weighed {
        mended: aim.value + by.dot(&rest, [1.0; 3]),
        by_cell: vec![0.0; own.fluid],
    };
    for (i, c) in from.iter().enumerate() {
        let doubt = heavier.0[i].dot(rest.u[i]).abs()
            + (heavier.1[i] * rest.p[i]).abs()
            + more.0[i].dot(left.u[i]).abs()
            + (more.1[i] * left.p[i]).abs();
        out.by_cell[*c as usize] += 0.5 * doubt;
    }
    if !(out.mended.is_finite() && out.doubt().is_finite()) {
        return Err(FlowError::Untold(
            "in cells half as large: they are no numbers there",
        ));
    }
    Ok(out)
}

#[cfg(test)]
#[path = "../adjoint_halves_tests.rs"]
mod tests;
