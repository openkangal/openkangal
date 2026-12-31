// SPDX-License-Identifier: AGPL-3.0-or-later
//! The equation of a potential at the nodes of some elements:
//! `∫ k (grad V + g) grad φ = 0`, for currents that keep what flows in and
//! out of every place the same.

use super::gauge::Groups;
use crate::beyond::Beyond;
use crate::direct::{Numbering, Ready};
use crate::{ElectroError, ElectroMesh, SolveOptions};
use kangal_field::vec3::{add, dot, V3};
use kangal_linsolve::Coo;

pub(super) type Gradients = [V3; 4];

/// The gradients of the corner functions of an element, and its volume.
pub(super) fn gradients(mesh: &ElectroMesh, t: usize) -> Result<(Gradients, f64), ElectroError> {
    let flat = || ElectroError::BadMesh("an element has no volume".into());
    let tet = mesh.element(t, false);
    tet.corner_gradients(&[0.25; 4]).ok_or_else(flat)
}

/// An element: its number, how well it conducts, and the part of the field
/// that is given.
pub(super) type Piece = (u32, f64, V3);

/// Solves for several given parts at once, all with the same elements and
/// conductivities. `fixed`: nodes whose potential is given, by case; every
/// connected set of elements without one gets one at 0.
pub(super) fn potentials(
    mesh: &ElectroMesh,
    cases: &[Vec<Piece>],
    fixed: &dyn Fn(usize, u32) -> Option<f64>,
    options: &SolveOptions,
) -> Result<Vec<Vec<f64>>, ElectroError> {
    let Some(first) = cases.first() else {
        return Ok(Vec::new());
    };
    let count = mesh.nodes.len();
    let mut there = vec![false; count];
    let mut groups = Groups::new(count);
    for (t, ..) in first {
        let nodes = mesh.tets[*t as usize];
        nodes.iter().for_each(|v| there[*v as usize] = true);
        (1..4).for_each(|k| {
            groups.join(nodes[0], nodes[k]);
        });
    }
    let mut held = vec![false; count];
    let is_fixed: Vec<bool> = (0..count as u32).map(|v| fixed(0, v).is_some()).collect();
    for v in (0..count).filter(|v| there[*v] && is_fixed[*v]) {
        held[groups.of(v as u32) as usize] = true;
    }
    // The first node of a set without a given one is held at 0.
    let mut free = there.clone();
    for v in 0..count {
        let set = groups.of(v as u32) as usize;
        if there[v] && !held[set] {
            held[set] = true;
            free[v] = false;
        }
        free[v] &= !is_fixed[v];
    }
    let numbers = Numbering::of(free.iter().copied());
    let mut a = Coo::new(numbers.count, numbers.count);
    let mut sides = vec![vec![0.0; numbers.count]; cases.len()];
    let given: Vec<Vec<f64>> = (0..cases.len())
        .map(|c| {
            (0..count as u32)
                .map(|v| fixed(c, v).unwrap_or(0.0))
                .collect()
        })
        .collect();
    for (i, (t, k, _)) in first.iter().enumerate() {
        let nodes = mesh.tets[*t as usize];
        let (g, volume) = gradients(mesh, *t as usize)?;
        for (v, gv) in nodes.iter().zip(&g) {
            let Some(row) = numbers.place[*v as usize] else {
                continue;
            };
            for (u, gu) in nodes.iter().zip(&g) {
                let entry = k * volume * dot(*gv, *gu);
                match numbers.place[*u as usize] {
                    Some(column) => a.push(row as usize, column as usize, entry),
                    None => {
                        for (side, given) in sides.iter_mut().zip(&given) {
                            side[row as usize] -= entry * given[*u as usize];
                        }
                    }
                }
            }
            for (side, case) in sides.iter_mut().zip(cases) {
                side[row as usize] -= k * volume * dot(case[i].2, *gv);
            }
        }
    }
    let solved = Ready::new(a.to_csr(), Beyond::default(), options)?.solve(&sides, options)?;
    Ok(solved
        .iter()
        .zip(&given)
        .map(|(s, given)| numbers.all(s, given))
        .collect())
}

/// `grad V + g` in an element.
pub(super) fn field(
    mesh: &ElectroMesh,
    t: usize,
    potential: &[f64],
    given: V3,
) -> Result<V3, ElectroError> {
    let (g, _) = gradients(mesh, t)?;
    let mut out = given;
    for (v, g) in mesh.tets[t].iter().zip(g) {
        add(&mut out, potential[*v as usize], g);
    }
    Ok(out)
}
