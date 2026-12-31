// SPDX-License-Identifier: AGPL-3.0-or-later
//! What follows from the displacements: strains, stresses, reactions, the
//! motion of the ends, and how well it all balances.

use super::cell::{strain_of, Cells, OWN};
use super::law::times;
use super::{FlatError, Slice, P2, V4};
use kangal_field::{larger, largest};
use kangal_linsolve::SolveError;
use std::collections::BTreeMap;

/// The result of a slice.
#[derive(Clone, Debug)]
pub struct FlatSolution {
    pub displacement: Vec<P2>,
    /// The force of the holds on the body, at each node; 0 where nothing is
    /// held. On the axis of a round body its part outwards is none.
    pub reaction: Vec<P2>,
    /// At the six nodes of each triangle: the mean of the triangles of its
    /// body that meet there. So a jump between two bodies stays.
    pub strain: Vec<[V4; 6]>,
    pub stress: Vec<[V4; 6]>,
    /// Of [`Slice::FlatEnds`]: the strain at the place the tilts are about and
    /// the two tilts, else 0.
    pub ends: [f64; 3],
    /// The force that pulls the ends of a long body and its two moments, about
    /// the place of the tilts or, with held ends, about `(0, 0)`; else 0.
    pub end_forces: [f64; 3],
    /// The energy in the elastic strain.
    pub energy: f64,
    pub balance: Balance,
}

/// How the forces add up.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Balance {
    /// The sum of the loads and of the reactions, along `x` and `y`; on a round
    /// body along the axis only.
    pub loads: P2,
    pub reactions: P2,
    /// The largest force left at a node that is not held, as a part of the
    /// largest one the strains of a triangle make there, each part of a strain
    /// taken by itself; 0 when nothing acts.
    pub left: f64,
}

impl FlatSolution {
    /// The largest equivalent stress (von Mises) and the triangle and node it
    /// is at.
    pub fn largest_mises(&self) -> (f64, usize, usize) {
        let mut out = (0.0, 0, 0);
        for (t, own) in self.stress.iter().enumerate() {
            for (k, s) in own.iter().enumerate() {
                let now = mises(s);
                if now > out.0 || now.is_nan() {
                    out = (now, t, k);
                }
            }
        }
        out
    }
}

/// The equivalent stress of von Mises.
pub fn mises(s: &V4) -> f64 {
    crate::von_mises(&[s[0], s[1], s[2], 0.0, 0.0, s[3]])
}

pub(super) fn recover(
    cells: &Cells,
    held: &[Option<f64>],
    load: &[f64],
    u: Vec<f64>,
    ends: [f64; 3],
    stopped: &dyn Fn() -> bool,
) -> Result<FlatSolution, FlatError> {
    let case = cells.case;
    let thin = matches!(case.slice, Slice::FlatStress { .. });
    let long = matches!(
        case.slice,
        Slice::FlatStrain { .. } | Slice::FlatEnds { .. }
    );
    let depth = case.slice.long();
    let mut inner = vec![0.0; u.len()];
    let mut size = 0.0;
    let mut energy = 0.0;
    let mut end_forces = [0.0; 3];
    // Strain and stress of each node of each body, and how many add to them.
    let mut means: BTreeMap<(usize, u32), ([V4; 2], f64)> = BTreeMap::new();
    for (t, nodes) in case.mesh.triangles.iter().enumerate() {
        if t % 512 == 0 && stopped() {
            return Err(SolveError::Stopped.into());
        }
        let body = cells.body(t);
        let law = &case.bodies[body].law;
        let d = law.matrix(&case.slice);
        let own = |i: usize| 2 * nodes[i / 2] as usize + i % 2;
        let moves: [f64; OWN] = std::array::from_fn(|i| u[own(i)]);
        let elastic = |strain: V4, free: V4| -> V4 { std::array::from_fn(|c| strain[c] - free[c]) };
        let steep = d.map(|row| row.map(f64::abs));
        let mut force = [0.0; OWN];
        // The same without anything that cancels: also a body without stress
        // has a size to measure what is left by.
        let mut whole = [0.0; OWN];
        for p in cells.points(t)? {
            let strain = strain_of(&p, &moves, &ends);
            let carried = elastic(strain, p.free);
            let most = times(
                &steep,
                std::array::from_fn(|c| strain[c].abs() + p.free[c].abs()),
            );
            for (w, row) in whole.iter_mut().zip(&p.rows) {
                *w += p.volume * (0..4).map(|c| row[c].abs() * most[c]).sum::<f64>();
            }
            let stress = times(&d, carried);
            for (f, row) in force.iter_mut().zip(&p.rows) {
                *f += p.volume * (0..4).map(|c| row[c] * stress[c]).sum::<f64>();
            }
            energy += 0.5 * p.volume * (0..4).map(|c| stress[c] * carried[c]).sum::<f64>();
            // The ends of a held body feel the force as well.
            let arms = match case.slice {
                Slice::FlatStrain { .. } => [1.0, p.place[0], p.place[1]],
                _ => p.ends,
            };
            if long {
                (0..3).for_each(|k| end_forces[k] += p.volume / depth * stress[2] * arms[k]);
            }
        }
        for (i, f) in force.into_iter().enumerate() {
            inner[own(i)] += f;
            size = larger(size, whole[i]);
        }
        for (p, node) in cells.at_nodes(t)?.into_iter().zip(nodes) {
            let mut strain = strain_of(&p, &moves, &ends);
            let mut carried = elastic(strain, p.free);
            if thin {
                carried[2] = law.across(carried);
                strain[2] = carried[2] + p.free[2];
            }
            let stress = times(&d, carried);
            let (sums, count) = means.entry((body, *node)).or_default();
            for c in 0..4 {
                sums[0][c] += strain[c];
                sums[1][c] += stress[c];
            }
            *count += 1.0;
        }
    }
    let mean = |which: usize| -> Vec<[V4; 6]> {
        let triangles = case.mesh.triangles.iter().enumerate();
        let of = |(t, nodes): (usize, &[u32; 6])| {
            nodes.map(|n| {
                let (sums, count) = &means[&(cells.body(t), n)];
                sums[which].map(|s| s / count)
            })
        };
        triangles.map(of).collect()
    };
    let (strain, stress) = (mean(0), mean(1));

    let round = case.slice == Slice::Round;
    let mut reaction = vec![[0.0; 2]; case.mesh.nodes.len()];
    let mut balance = Balance::default();
    let mut left = 0.0;
    for (i, held) in held.iter().enumerate() {
        let (node, k) = (i / 2, i % 2);
        let missing = inner[i] - load[i];
        if held.is_none() {
            left = larger(left, missing.abs());
        } else if !(k == 0 && cells.on_axis(node)) {
            reaction[node][k] = missing;
        }
        if k == 1 || !round {
            balance.loads[k] += load[i];
            balance.reactions[k] += reaction[node][k];
        }
    }
    let size = larger(size, largest(load.iter().map(|f| f.abs())));
    balance.left = if left == 0.0 { 0.0 } else { left / size };
    let displacement = u.chunks_exact(2).map(|u| [u[0], u[1]]).collect();
    Ok(FlatSolution {
        displacement,
        reaction,
        strain,
        stress,
        ends,
        end_forces,
        energy,
        balance,
    })
}
