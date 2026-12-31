// SPDX-License-Identifier: AGPL-3.0-or-later
//! The stress at the nodes of a sector as the whole wheel has it. A node on a
//! cut face has elements of this sector on one side only; those on the other
//! side belong to the next one, and are the elements at the other cut face,
//! turned. Both count, so the two cuts say the same.
//! Design: `docs/design/loaded-states.md`, "Wheels".

use super::sector::{turn, Side, Weights};
use super::{LoadedError, Sector};
use crate::conditions::vector::{norm, sub};
use crate::{recover_with, Solution};
use std::collections::BTreeSet;

/// xx yy zz yz xz xy.
pub(super) type Voigt = [f64; 6];

/// Nodes nearer to the axis than this part of the size of the mesh are on it.
const ON_AXIS: f64 = 1e-9;
/// Cuts that move apart by more than this part of the largest displacement are
/// not tied, and the state is not that of a wheel. Sound ties of very coarse
/// and unlike meshes stay below 0.05, ties with every other equation missing
/// come to 0.13 and more. The jump of the stress tells nothing: at a held corner
/// on the cut it is as large as the largest stress in a sound wheel, with
/// meshes that match as well, and no finer mesh takes it away.
const APART: f64 = 0.1;

/// The stress at every node, averaged over its elements in the wheel, under
/// displacements alike in all sectors ([`super::wheel_state`]). Refused when
/// under them the two cuts do not stay together.
pub fn sector_stress(
    sector: &Sector,
    solution: &Solution,
    stopped: &dyn Fn() -> bool,
) -> Result<Vec<Voigt>, LoadedError> {
    let own = recover_with(sector.mesh, sector.problem, solution, stopped)?.nodal;
    let displacement = |n: usize| [0, 1, 2].map(|k| solution.displacement[3 * n + k]);
    let cuts = Cuts::of(sector)?;
    let mut out = own.clone();
    let on_axis = cuts.on_axis(&|_, n| own[n]);
    let apart = cuts.join(
        &mut out,
        0,
        &|_, n| own[n],
        &|_, n| displacement(n),
        &on_axis,
    );
    let nodes = 0..sector.mesh.nodes.len();
    let largest = nodes
        .map(|n| norm(displacement(n)))
        .fold(0.0, kangal_field::larger);
    together(apart, largest)?;
    Ok(out)
}

/// Refuses cuts that are `apart` in a wheel that moves by `largest`.
pub(super) fn together(apart: f64, largest: f64) -> Result<(), LoadedError> {
    match apart > APART * largest {
        true => Err(LoadedError::CutsApart(apart / largest)),
        false => Ok(()),
    }
}

/// Stress or motion of a node of a sector, in the axes of that sector.
pub(super) type At<'a, const N: usize> = &'a dyn Fn(usize, usize) -> [f64; N];

/// How the cut faces of a sector meet those of its neighbours.
pub(super) struct Cuts<'a> {
    sector: &'a Sector<'a>,
    /// How many elements each node has in one sector.
    elements: Vec<f64>,
    met: [(Side, Vec<(u32, Weights)>); 2],
    axis: BTreeSet<usize>,
}

impl<'a> Cuts<'a> {
    pub(super) fn of(sector: &'a Sector<'a>) -> Result<Cuts<'a>, LoadedError> {
        let mut elements = vec![0.0; sector.mesh.nodes.len()];
        for &n in sector.mesh.blocks.iter().flat_map(|b| &b.conn) {
            elements[n as usize] += 1.0;
        }
        let met = [
            (Side::High, sector.meet(Side::High)?),
            (Side::Low, sector.meet(Side::Low)?),
        ];
        let all = met.iter().flat_map(|m| &m.1).map(|m| m.0);
        let axis = all.filter(|&n| is_on_axis(sector, n));
        Ok(Cuts {
            elements,
            axis: axis.map(|n| n as usize).collect(),
            met,
            sector,
        })
    }

    /// The stress of the nodes on the axis, the mean over all sectors, in the
    /// axes of the first one.
    pub(super) fn on_axis(&self, stress: At<6>) -> Vec<(usize, Voigt)> {
        let (sector, count) = (self.sector, self.sector.count);
        let of = |&at: &usize| {
            let all = (0..count).map(|j| {
                let angle = j as f64 * sector.step();
                turned(sector, &stress(j, at), angle)
            });
            let sum = all.fold([0.0; 6], |s, t| std::array::from_fn(|i| s[i] + t[i]));
            (at, sum.map(|x| x / count as f64))
        };
        self.axis.iter().map(of).collect()
    }

    /// Lets the nodes on the cuts of sector `j`, whose own stress is in `out`,
    /// count their elements in the next sectors. Gives how far the cuts are
    /// apart.
    pub(super) fn join(
        &self,
        out: &mut [Voigt],
        j: usize,
        stress: At<6>,
        motion: At<3>,
        on_axis: &[(usize, Voigt)],
    ) -> f64 {
        let (sector, count) = (self.sector, self.sector.count);
        let mut apart = 0.0f64;
        for (side, met) in &self.met {
            let (next, angle) = match side {
                Side::High => ((j + 1) % count, sector.step()),
                Side::Low => ((j + count - 1) % count, -sector.step()),
            };
            for (n, weights) in met {
                let at = *n as usize;
                if self.axis.contains(&at) {
                    continue;
                }
                // Meshes that match: every element counts alike, as inside.
                let (here, there) = match weights[..] {
                    [(c, _)] => (self.elements[at], self.elements[c as usize]),
                    _ => (1.0, 1.0),
                };
                let own = stress(j, at);
                let across = turned(sector, &mean(&|n| stress(next, n), weights), angle);
                let beyond = mean(&|n| motion(next, n), weights);
                let beyond = turn(beyond, sector.axis.direction, angle);
                apart = kangal_field::larger(apart, norm(sub(motion(j, at), beyond)));
                out[at] =
                    std::array::from_fn(|i| (here * own[i] + there * across[i]) / (here + there));
            }
        }
        for (at, s) in on_axis {
            out[*at] = turned(sector, s, -(j as f64) * sector.step());
        }
        apart
    }
}

fn is_on_axis(sector: &Sector, node: u32) -> bool {
    let from = sub(sector.mesh.nodes[node as usize], sector.axis.point);
    let moved = sub(sector.turned(from), from);
    norm(moved) <= ON_AXIS * norm(from).max(1.0)
}

/// The mean of the values `at` the nodes with their weights.
fn mean<const N: usize>(at: &dyn Fn(usize) -> [f64; N], weights: &Weights) -> [f64; N] {
    let values: Vec<_> = weights.iter().map(|&(n, w)| (at(n as usize), w)).collect();
    std::array::from_fn(|i| values.iter().map(|(v, w)| w * v[i]).sum())
}

/// `R s Rᵀ` for the turn `R` about the axis by `angle`.
fn turned(sector: &Sector, s: &Voigt, angle: f64) -> Voigt {
    let [xx, yy, zz, yz, xz, xy] = *s;
    let turn = |v| turn(v, sector.axis.direction, angle);
    // Rows of `s Rᵀ`, then the columns of the result.
    let rows = [[xx, xy, xz], [xy, yy, yz], [xz, yz, zz]].map(turn);
    let columns = [0, 1, 2].map(|k| turn([rows[0][k], rows[1][k], rows[2][k]]));
    [
        columns[0][0],
        columns[1][1],
        columns[2][2],
        columns[2][1],
        columns[2][0],
        columns[1][0],
    ]
}
