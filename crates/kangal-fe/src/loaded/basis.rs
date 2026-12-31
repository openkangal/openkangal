// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a response by modes needs from a structure: its modes, how loads and
//! the motion of its base push them, and the displacement the modes leave out.

use super::assembled::Assembled;
use super::buckling::not_positive;
use super::free::{self, dot};
use super::modes::{modes_of, Vibrating};
use super::parts::{Added, PerPair, Softening, EVEN};
use super::{LoadedError, LoadedMode, Prestress, Subject};
use crate::system::SolveOptions;
use kangal_linsolve::Pencil;

/// What drives a structure, at the value 1.
#[derive(Clone, Copy, Debug)]
pub enum Push<'a> {
    /// Three forces per node, body after body.
    Forces(&'a [f64]),
    /// Everything that holds the structure moves along this direction, with an
    /// acceleration of its length.
    Base([f64; 3]),
    /// Some of what holds it moves, the rest stands still: the displacement at
    /// rest of all nodes (three each) that goes with it, at the acceleration
    /// 1. The structure is strained by it too.
    Carried(&'a [f64]),
}

/// How one push meets the modes.
#[derive(Clone, Debug)]
pub struct Pushed {
    /// Per mode the force on it; for a base of the opposite sign as the mass
    /// is slow.
    pub forces: Vec<f64>,
    /// The displacement at rest under the push less what the modes give:
    /// three values per node.
    pub rest: Vec<f64>,
    /// The work of the forces at rest, `F K⁻¹ F`, without what moves a free
    /// structure as a whole; for a base the mass times the square of its
    /// acceleration.
    pub whole: f64,
}

#[derive(Clone, Debug)]
pub struct ModalBasis {
    pub mass: f64,
    /// By rising frequency, for a modal mass of 1.
    pub modes: Vec<LoadedMode>,
    /// In the order asked for.
    pub pushed: Vec<Pushed>,
}

/// All freedoms when everything moves by `a` as one: the nodes, and the points
/// after them, which do not turn.
pub(super) fn as_one(a: [f64; 3], nodes: usize, freedoms: usize) -> Vec<f64> {
    let mut along = vec![0.0; freedoms];
    let (of_nodes, of_points) = along.split_at_mut(3 * nodes);
    of_nodes
        .chunks_exact_mut(3)
        .for_each(|u| u.copy_from_slice(&a));
    of_points
        .chunks_exact_mut(6)
        .for_each(|p| p[..3].copy_from_slice(&a));
    along
}

/// The lowest `count` modes of a structure and what `pushes` do to it.
/// `free`: the motions nothing holds, three values per node each; they come
/// first among the modes, with the frequency 0, and do not count in `count`.
/// Such a structure is pushed by forces only. `stress` as in [`super::LoadedRequest`].
pub fn modal_basis(
    subject: Subject,
    densities: &[f64],
    count: usize,
    pushes: &[Push],
    free: &[Vec<f64>],
    stress: Option<&[Prestress]>,
    options: &SolveOptions,
) -> Result<ModalBasis, LoadedError> {
    subject.check()?;
    if count == 0 {
        return Err(LoadedError::BadInput("the number of modes"));
    }
    let (meshes, laws) = (subject.meshes(), subject.laws()?);
    let mass = PerPair::mass_of(&subject, densities, options.stopped)?;
    let softening = match stress {
        Some(s) => Softening::of(&subject, densities, s, options.stopped)?,
        None => Softening::None,
    };
    let stress = stress
        .map(|s| PerPair::stress(&meshes, &laws, s, options.stopped))
        .transpose()?;
    let mut added = Added::default();
    if let Some(stress) = &stress {
        added.push(stress, EVEN);
    }
    added.soften(&softening, Some(&mass));
    let shift = if free.is_empty() {
        0.0
    } else {
        free::shift(&meshes, &subject.materials(), densities)
    };
    if shift > 0.0 {
        added.push(&mass, EVEN.map(|e| shift * e));
    }
    let assembled =
        Assembled::new(&subject, &added, options).map_err(|e| not_positive(e, stress.is_some()))?;
    let nodes: usize = meshes.iter().map(|m| m.nodes.len()).sum();
    let vibrating = Vibrating {
        assembled: &assembled,
        mass: &mass,
        stopped: options.stopped,
    };
    let mut modes = free::rigid_modes(&subject, &vibrating, free, shift, nodes)?;
    let known: Vec<Vec<f64>> = modes.iter().map(|m| m.0.clone()).collect();
    modes.extend(modes_of(&vibrating, &known, shift, count, nodes)?);

    let freedoms = assembled.expand(&vec![0.0; assembled.size()]).len();
    let mut sides = Vec::with_capacity(pushes.len());
    let mut wholes = Vec::with_capacity(pushes.len());
    for push in pushes {
        let mut f = vec![0.0; freedoms];
        match push {
            Push::Forces(own) if own.len() == 3 * nodes => {
                f[..3 * nodes].copy_from_slice(own);
                wholes.push(None);
            }
            Push::Forces(_) => return Err(LoadedError::BadInput("the forces on the nodes")),
            Push::Base(_) | Push::Carried(_) if shift > 0.0 => {
                return Err(LoadedError::BadInput(
                    "a base that moves where nothing holds the structure",
                ))
            }
            Push::Carried(u) if u.len() == 3 * nodes => {
                let mut along = subject.with_points(u)?;
                along.resize(freedoms, 0.0);
                mass.apply(&along, &mut f);
                wholes.push(Some(dot(&f, &along)));
                f.iter_mut().for_each(|f| *f = -*f);
            }
            Push::Carried(_) => return Err(LoadedError::BadInput("the motion of a support")),
            Push::Base(a) => {
                mass.apply(&as_one(*a, nodes, freedoms), &mut f);
                f.iter_mut().for_each(|f| *f = -*f);
                wholes.push(Some(mass.total() * a.iter().map(|a| a * a).sum::<f64>()));
            }
        }
        sides.push(assembled.gather(&f));
    }
    // What moves a free structure as a whole strains it only by the rest: the
    // forces less the inertia of that motion.
    let mut straining = sides.clone();
    for q in &known {
        let mut weighed = vec![0.0; q.len()];
        vibrating.mass(q, &mut weighed);
        for side in &mut straining {
            let part = dot(q, side);
            side.iter_mut()
                .zip(&weighed)
                .for_each(|(s, w)| *s -= part * w);
        }
    }
    let still = assembled.solve_all(&straining, options.stopped)?;
    let mut pushed = Vec::with_capacity(pushes.len());
    for (((side, straining), still), whole) in sides.iter().zip(&straining).zip(&still).zip(wholes)
    {
        let mut rest = assembled.expand(still);
        rest.truncate(3 * nodes);
        let mut forces = Vec::with_capacity(modes.len());
        for (vector, mode) in &modes {
            let force = dot(vector, side);
            // The solution has a rigid motion only by rounding, and that is
            // taken out as well.
            let part = if mode.omega2 > 0.0 {
                force / (mode.omega2 + shift)
            } else {
                dot(vector, straining) / shift
            };
            rest.iter_mut()
                .zip(&mode.shape)
                .for_each(|(r, s)| *r -= part * s);
            forces.push(force);
        }
        pushed.push(Pushed {
            forces,
            rest,
            whole: whole.unwrap_or_else(|| dot(still, straining)),
        });
    }
    Ok(ModalBasis {
        mass: mass.total(),
        modes: modes.into_iter().map(|m| m.1).collect(),
        pushed,
    })
}
