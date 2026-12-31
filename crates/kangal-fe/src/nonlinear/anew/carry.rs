// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the points of a body carry, brought to the points of the same elements
//! with other nodes. Only what cannot be worked out again goes over: the
//! elastic strain and the middle of the yield surface in the axes of the room,
//! the gathered plastic and creep strain, the work, and the volume over that
//! without load. The stress follows from them, so it never leaves its curve
//! (Lee and Bathe 1994). Design: `docs/design/nonlinear.md`, "Elements put
//! right".

use super::super::plastic::Memory;
use super::super::renewed::{drawn_by, in_room, rubber_in_room};
use super::super::solid::Solid;
use super::super::swelling::Swelling;
use super::super::tensor::{column, deviator, matrix, V6};
use super::super::uneven::Here;
use super::super::Law;
use crate::element::shape;
use kangal_field::{ElementSearch, Mesh};

/// The logarithm of the volume over that without load, the plastic and the
/// creep strain gathered, the stress and the work, then the elastic strain and
/// the middle of the yield surface.
const COUNT: usize = 17;
type Values = [f64; COUNT];
const PLASTIC: usize = 1;
const CREPT: usize = 2;
const LEFT: usize = 5;
const BACK: usize = 11;

/// What the points of the elements at their new places begin with.
pub(super) struct Carried {
    pub memory: Vec<Memory>,
    /// See [`Solid::ratios`].
    pub ratios: Vec<f64>,
    /// The gathered plastic strain times the volume, before and after.
    pub strain: [f64; 2],
}

fn six(v: &Values, from: usize) -> V6 {
    std::array::from_fn(|k| v[from + k])
}

fn of_point(solid: &Solid, memory: &Memory, f: &[[f64; 3]; 3], ratio: f64) -> Values {
    let own = match &solid.law {
        Law::Rubber { .. } => rubber_in_room(memory, f),
        law => in_room(memory, f, law.shear(), &Here::PLAIN),
    };
    let mut out = [0.0; COUNT];
    let scalars = [
        ratio.ln(),
        memory.gathered,
        memory.crept,
        memory.stress,
        memory.work,
    ];
    out[..LEFT].copy_from_slice(&scalars);
    out[LEFT..BACK].copy_from_slice(&column(&own.left));
    out[BACK..].copy_from_slice(&column(&own.back));
    out
}

/// Carries what the points of `old` have at the displacements `u` of all
/// bodies over to those of `new`: the same elements with their nodes at
/// `there.nodes`, those of `old` being at `here.nodes`. A point keeps its own
/// value and gets by how much a smooth field through the old points differs
/// between the two places; so what did not move changes nothing. `None` where a
/// place is not found.
pub(super) fn carry(
    (old, u, swelling): (&Solid, &[f64], &Swelling),
    memory: &[Memory],
    new: &Solid,
    [here, there]: [&Mesh; 2],
) -> Option<Carried> {
    let mut values = Vec::with_capacity(old.count());
    let mut volumes = Vec::with_capacity(old.count());
    for e in 0..old.elements() {
        let moved = old.moved(u, e);
        let apart = old.apart_at(e, (&moved, true), swelling, memory);
        for (p, i) in old.points(e).enumerate() {
            let place = old.place(e, p);
            let f = place.gradient(&moved);
            let off = apart.as_ref().map_or(0.0, |a| a.off(p));
            let ratio = old.read(&swelling.ratio, e, p) + off;
            values.push(of_point(old, &memory[i], &f, ratio));
            volumes.push(place.volume * super::super::tensor::det(&f));
        }
    }
    let smooth = at_nodes(old, &values, &volumes);
    let read = |weights: &mut dyn Iterator<Item = (u32, f64)>| -> Values {
        let mut out = [0.0; COUNT];
        for (n, w) in weights {
            let own = &smooth[n as usize];
            (0..COUNT).for_each(|k| out[k] += w * own[k]);
        }
        out
    };
    let search = ElementSearch::new(here).ok()?;
    let most = |k: usize| kangal_field::largest(values.iter().map(|v| v[k]));
    let (most_plastic, most_crept) = (most(PLASTIC), most(CREPT));
    let mut out = Carried {
        memory: Vec::with_capacity(old.count()),
        ratios: Vec::with_capacity(old.count()),
        strain: [0.0; 2],
    };
    for e in 0..old.elements() {
        let conn = old.element(e);
        let stayed = |n: &u32| here.nodes[*n as usize] == there.nodes[*n as usize];
        let still = conn.iter().all(stayed);
        let kind = old.kind(e);
        for (p, i) in old.points(e).enumerate() {
            let mut v = values[i];
            if !still {
                let shapes = shape(kind.ty, kind.rule[p].0).0;
                let own = || conn.iter().copied().zip(shapes);
                let mut at = [0.0; 3];
                for (n, w) in own() {
                    (0..3).for_each(|k| at[k] += w * there.nodes[n as usize][k]);
                }
                let place = search.locate(at)?;
                let before = read(&mut own());
                let after = read(&mut search.weights(&place));
                (0..COUNT).for_each(|k| v[k] += after[k] - before[k]);
                v[PLASTIC] = v[PLASTIC].clamp(0.0, most_plastic);
                v[CREPT] = v[CREPT].clamp(0.0, most_crept);
                v[3] = v[3].max(0.0);
                v[4] = v[4].max(0.0);
            }
            out.strain[0] += volumes[i] * values[i][PLASTIC];
            out.strain[1] += new.of_points[i] * v[PLASTIC];
            out.ratios.push(v[0].exp());
            out.memory.push(Memory {
                gathered: v[PLASTIC],
                crept: v[CREPT],
                stress: v[3],
                work: v[4],
                back: deviator(&six(&v, BACK)),
                start: drawn_by(&matrix(&deviator(&six(&v, LEFT)))),
                ..Memory::NEW
            });
        }
    }
    Some(out)
}

/// The values of the points at the nodes: the straight run through the points of
/// each element, by the volumes of the elements around a node.
fn at_nodes(solid: &Solid, values: &[Values], volumes: &[f64]) -> Vec<Values> {
    let mut out = vec![[0.0; COUNT]; solid.mesh.nodes.len()];
    let mut all = vec![0.0; out.len()];
    for e in 0..solid.elements() {
        let points = solid.points(e);
        let volume: f64 = volumes[points.clone()].iter().sum();
        let own = solid.kind(e).to_nodes(&values[points]);
        for (&n, v) in solid.element(e).iter().zip(&own) {
            let n = n as usize;
            all[n] += volume;
            (0..COUNT).for_each(|k| out[n][k] += volume * v[k]);
        }
    }
    for (v, volume) in out.iter_mut().zip(&all) {
        if *volume > 0.0 {
            v.iter_mut().for_each(|v| *v /= volume);
        }
    }
    out
}
