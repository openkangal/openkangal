// SPDX-License-Identifier: AGPL-3.0-or-later
//! How a steady current spreads in coils and conductors: for 1 A, by element,
//! so that nowhere charge is left behind.

use super::potential::{field, gradients, potentials, Piece};
use crate::{small, ElectroError, ElectroMesh, SolveOptions};
use kangal_field::vec3::{add, cross, dot, norm, sub, V3};
use std::collections::BTreeSet;
use std::f64::consts::TAU;

/// The density of a current of 1 A.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Flow {
    /// 1/mm², by element.
    pub density: Vec<(u32, V3)>,
    /// Ω: what 1 A heats, in W.
    pub resistance: f64,
}

/// What the current runs in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// Solid metal: it spreads as the resistance wants.
    Solid,
    /// Many thin wires side by side: everywhere as dense.
    Wound,
}

/// Faces where a current of its own goes in.
#[derive(Clone, Debug, PartialEq)]
pub struct Terminal {
    pub name: String,
    pub faces: Vec<[u32; 3]>,
}

/// The elements of `regions` with their conductivities (S/mm by region).
fn pieces(mesh: &ElectroMesh, regions: &[u32], conductivity: &[f64]) -> Vec<(u32, f64)> {
    let own = (0..mesh.tets.len()).filter(|t| regions.contains(&mesh.region[*t]));
    own.map(|t| (t as u32, conductivity[mesh.region[t] as usize]))
        .collect()
}

/// The part of the density along `e`, spread evenly: directions first, then
/// what is needed to leave no charge behind.
fn wound(
    mesh: &ElectroMesh,
    e: &[(u32, V3)],
    options: &SolveOptions,
) -> Result<Vec<(u32, V3)>, ElectroError> {
    let most = e
        .iter()
        .map(|(_, e)| norm(*e))
        .fold(0.0, kangal_field::larger);
    let way = |(t, e): &(u32, V3)| -> Piece {
        let size = norm(*e).max(1e-9 * most);
        (*t, 1.0, e.map(|v| v / size))
    };
    let case: Vec<Piece> = e.iter().map(way).collect();
    let v = potentials(mesh, std::slice::from_ref(&case), &|_, _| None, options)?;
    case.iter()
        .map(|(t, _, given)| Ok((*t, field(mesh, *t as usize, &v[0], *given)?)))
        .collect()
}

/// `j` scaled to 1 A, which it carries when its product with `e`, the field
/// of 1 V, is 1 W.
fn for_one_ampere(
    mesh: &ElectroMesh,
    j: Vec<(u32, V3)>,
    e: &[(u32, V3)],
    conductivity: &[f64],
) -> Flow {
    let volume = |t: u32| mesh.volume(t as usize);
    let current: f64 = (j.iter().zip(e))
        .map(|((t, j), (_, e))| volume(*t) * dot(*j, *e))
        .sum();
    let density: Vec<(u32, V3)> = (j.into_iter())
        .map(|(t, j)| (t, j.map(|v| v / current)))
        .collect();
    let heat = |(t, j): &(u32, V3)| {
        volume(*t) * dot(*j, *j) / conductivity[mesh.region[*t as usize] as usize]
    };
    Flow {
        resistance: density.iter().map(heat).sum(),
        density,
    }
}

/// Part of a turn below which a body does not go around the axis at all.
const CLOSED: f64 = 1e-6;

/// The current in closed rings around the line through `point` along the
/// unit vector `axis`, right-handed about it.
pub fn ring(
    mesh: &ElectroMesh,
    regions: &[u32],
    [point, axis]: [V3; 2],
    way: Way,
    conductivity: &[f64],
    options: &SolveOptions,
) -> Result<Flow, ElectroError> {
    let u = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0]].map(|k| cross(axis, k));
    let u = if norm(u[0]) > norm(u[1]) { u[0] } else { u[1] };
    let size = norm(u);
    let u = u.map(|v| v / size);
    let v = cross(axis, u);
    let angle: Vec<f64> = (mesh.nodes.iter())
        .map(|p| {
            let r = sub(*p, point);
            dot(r, v).atan2(dot(r, u)) / TAU
        })
        .collect();
    // Parts of a turn from one node to another, the short way.
    let step = |a: u32, b: u32| {
        let d = angle[b as usize] - angle[a as usize];
        d - d.round()
    };
    let mut case: Vec<Piece> = Vec::new();
    for (t, k) in pieces(mesh, regions, conductivity) {
        let n = mesh.tets[t as usize];
        let (g, _) = gradients(mesh, t as usize)?;
        let own = [1, 2, 3].map(|i| step(n[0], n[i]));
        let closes = |i: usize, j: usize| (own[i] + step(n[i + 1], n[j + 1]) - own[j]).abs() < 0.5;
        if !(closes(0, 1) && closes(1, 2) && closes(2, 0)) {
            return Err(ElectroError::NoWay(
                "the axis goes through the winding itself; it belongs into its hole".into(),
            ));
        }
        let mut given = [0.0; 3];
        for (i, s) in own.into_iter().enumerate() {
            add(&mut given, s, g[i + 1]);
        }
        case.push((t, k, given));
    }
    let volts = potentials(mesh, std::slice::from_ref(&case), &|_, _| None, options)?;
    let volts = volts.first().ok_or_else(no_ring)?;
    let mut e = Vec::with_capacity(case.len());
    let (mut left, mut whole) = (0.0, 0.0);
    for (t, _, given) in &case {
        let own = field(mesh, *t as usize, volts, *given)?;
        let volume = mesh.volume(*t as usize);
        left += volume * dot(own, own);
        whole += volume * dot(*given, *given);
        e.push((*t, own));
    }
    if !(left > CLOSED * whole) {
        return Err(no_ring());
    }
    let j = match way {
        Way::Solid => with_conductivity(mesh, &e, conductivity),
        Way::Wound => wound(mesh, &e, options)?,
    };
    Ok(for_one_ampere(mesh, j, &e, conductivity))
}

fn no_ring() -> ElectroError {
    ElectroError::NoWay("the winding is not a closed ring around its axis".into())
}

fn with_conductivity(mesh: &ElectroMesh, e: &[(u32, V3)], conductivity: &[f64]) -> Vec<(u32, V3)> {
    let own = |(t, e): &(u32, V3)| {
        let k = conductivity[mesh.region[*t as usize] as usize];
        (*t, e.map(|v| k * v))
    };
    e.iter().map(own).collect()
}

/// The currents in solid metal from each of `terminals`, one after the other with 1 A and
/// the others with none, to the common way out.
pub fn between(
    mesh: &ElectroMesh,
    regions: &[u32],
    terminals: &[Terminal],
    out: &[[u32; 3]],
    conductivity: &[f64],
    options: &SolveOptions,
) -> Result<Vec<Flow>, ElectroError> {
    let nodes = |faces: &[[u32; 3]]| faces.iter().flatten().copied().collect::<BTreeSet<u32>>();
    let ends: Vec<BTreeSet<u32>> = terminals.iter().map(|t| nodes(&t.faces)).collect();
    let exit = nodes(out);
    for (i, a) in ends.iter().enumerate() {
        let others = ends[..i].iter().chain([&exit]);
        if a.is_empty() || others.into_iter().any(|b| !a.is_disjoint(b)) {
            let why = "it needs faces of its own, apart from where other currents go in or out";
            let name = &terminals[i].name;
            return Err(ElectroError::NoWay(format!("{name}: {why}")));
        }
    }
    let own = pieces(mesh, regions, conductivity);
    let case: Vec<Piece> = own.iter().map(|(t, k)| (*t, *k, [0.0; 3])).collect();
    let cases = vec![case; terminals.len()];
    let fixed = |c: usize, v: u32| match ends.iter().position(|e| e.contains(&v)) {
        Some(i) => Some(f64::from(u8::from(i == c))),
        None => exit.contains(&v).then_some(0.0),
    };
    let volts = potentials(mesh, &cases, &fixed, options)?;
    // The field pushes the current from the high end to the low one.
    let mut all = Vec::new();
    for v in &volts {
        let e = |(t, _): &(u32, f64)| {
            let e = field(mesh, *t as usize, v, [0.0; 3])?;
            Ok((*t, e.map(|v| -v)))
        };
        let e: Result<Vec<(u32, V3)>, ElectroError> = own.iter().map(e).collect();
        all.push(e?);
    }
    let conductance = |a: &[(u32, V3)], b: &[(u32, V3)]| -> f64 {
        let both = a.iter().zip(b).zip(&own);
        both.map(|(((t, a), (_, b)), (_, k))| k * mesh.volume(*t as usize) * dot(*a, *b))
            .sum()
    };
    let matrix: Vec<Vec<f64>> = (all.iter())
        .map(|a| all.iter().map(|b| conductance(a, b)).collect())
        .collect();
    let mut flows = Vec::new();
    for (i, terminal) in terminals.iter().enumerate() {
        let mut side = vec![0.0; terminals.len()];
        side[i] = 1.0;
        let none = || {
            let why = "no metal leads from it to a way out";
            ElectroError::NoWay(format!("{}: {why}", terminal.name))
        };
        let weights = small::solve(matrix.clone(), side).ok_or_else(none)?;
        let mut e: Vec<(u32, V3)> = own.iter().map(|(t, _)| (*t, [0.0; 3])).collect();
        for (w, part) in weights.iter().zip(&all) {
            for ((_, e), (_, p)) in e.iter_mut().zip(part) {
                add(e, *w, *p);
            }
        }
        let density = with_conductivity(mesh, &e, conductivity);
        let heat =
            |((t, j), (_, e)): (&(u32, V3), &(u32, V3))| mesh.volume(*t as usize) * dot(*j, *e);
        flows.push(Flow {
            resistance: density.iter().zip(&e).map(heat).sum(),
            density,
        });
    }
    Ok(flows)
}
