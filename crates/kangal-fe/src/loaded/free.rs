// SPDX-License-Identifier: AGPL-3.0-or-later
//! What nothing holds: the motions of a structure as a rigid body, as modes
//! without a frequency. Its stiffness alone cannot be factorised, so a small
//! part of the mass is added to it (`K + s M`), which moves every square of a
//! natural frequency by `s` and no shape. Design:
//! `docs/design/response-by-modes.md`, "Free structures".

use super::assembled::Assembled;
use super::modes::{LoadedMode, Vibrating};
use super::parts::PerPair;
use super::{LoadedError, Subject};
use crate::coupling::masses::straight;
use crate::modal::{participation, SHIFT};
use crate::Material;
use kangal_field::Mesh;
use kangal_linsolve::Pencil;

/// How far a motion may be from one that strains nothing.
const HELD: f64 = 1e-4;
/// A motion this small beside the ones before it is made of them.
const TWICE: f64 = 1e-6;

/// The part of the mass to add, 1/s²: well below the square of the first
/// natural frequency of any but a very slender part.
pub(super) fn shift(meshes: &[&Mesh], materials: &[Material], densities: &[f64]) -> f64 {
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for x in meshes.iter().flat_map(|m| &m.nodes) {
        for k in 0..3 {
            lo[k] = lo[k].min(x[k]);
            hi[k] = hi[k].max(x[k]);
        }
    }
    let size2: f64 = (0..3).map(|k| (hi[k] - lo[k]).powi(2)).sum();
    let softest = materials.iter().map(|m| m.e).fold(f64::INFINITY, f64::min);
    let heaviest = densities.iter().copied().fold(0.0, f64::max);
    SHIFT * softest / heaviest / size2
}

/// `motions` (three values per node each) as modes with their unknowns.
/// `vibrating` has the shifted stiffness.
pub(super) fn rigid_modes(
    subject: &Subject,
    vibrating: &Vibrating,
    motions: &[Vec<f64>],
    shift: f64,
    nodes: usize,
) -> Result<Vec<(Vec<f64>, LoadedMode)>, LoadedError> {
    let (assembled, mass): (&Assembled, &PerPair) = (vibrating.assembled, vibrating.mass);
    let freedoms = assembled.expand(&vec![0.0; assembled.size()]).len();
    let mut out: Vec<(Vec<f64>, LoadedMode)> = Vec::with_capacity(motions.len());
    let mut heavy: Vec<Vec<f64>> = Vec::with_capacity(motions.len());
    for motion in motions {
        if motion.len() != 3 * nodes {
            return Err(LoadedError::BadInput("a free motion"));
        }
        // Where nothing strains, `(K + s M) q = s M u` gives the motion back,
        // with the points of joints that go along.
        let mut u = subject.with_points(motion)?;
        u.resize(freedoms, 0.0);
        let mut f = vec![0.0; freedoms];
        mass.apply(&u, &mut f);
        f.iter_mut().for_each(|f| *f *= shift);
        let mut q = vibrating.solve(&assembled.gather(&f))?;
        let back = assembled.expand(&q);
        let size = |v: &mut dyn Iterator<Item = f64>| v.map(|v| v * v).sum::<f64>().sqrt();
        let off = size(&mut back.iter().zip(motion).map(|(b, u)| b - u));
        let strainless = off <= HELD * size(&mut motion.iter().copied());
        if !strainless {
            return Err(LoadedError::BadInput("a free motion that something holds"));
        }
        let mut weighed = vec![0.0; q.len()];
        vibrating.mass(&q, &mut weighed);
        let before = dot(&q, &weighed);
        // Twice, so that rounding leaves nothing of the others.
        for _ in 0..2 {
            for ((other, _), heavy) in out.iter().zip(&heavy) {
                let part = dot(&q, heavy);
                q.iter_mut().zip(other).for_each(|(q, o)| *q -= part * o);
            }
        }
        vibrating.mass(&q, &mut weighed);
        let own = dot(&q, &weighed);
        if own <= TWICE * before {
            continue;
        }
        let by = own.sqrt().recip();
        q.iter_mut().chain(&mut weighed).for_each(|v| *v *= by);
        let mut shape = assembled.expand(&q);
        let mut momentum = vec![0.0; shape.len()];
        mass.apply(&shape, &mut momentum);
        shape.truncate(3 * nodes);
        let mode = LoadedMode {
            omega2: 0.0,
            shape,
            participation: participation(&straight(&momentum, nodes), mass.total()),
            remainder: 0.0,
        };
        out.push((q, mode));
        heavy.push(weighed);
    }
    Ok(out)
}

pub(super) fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}
