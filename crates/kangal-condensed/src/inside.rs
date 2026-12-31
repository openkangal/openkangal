// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a condensed part does not know of itself: the rest inside it, and how
//! far its frequencies are too high.

use crate::condense::Way;
use crate::free::Free;
use crate::held::Held;
use crate::part::{add, dot, times};
use crate::{CondenseError, Condensed, Part};
use kangal_linsolve::Pencil;

/// What the motions left out do at rest at one moment, to be added to
/// [`Condensed::whole`]: `force` acts on the unknowns, `faster` are the
/// accelerations of the kept numbers. For a part condensed by [`Way::Held`].
pub fn rest_inside(
    part: &Part,
    condensed: &Condensed,
    force: &[f64],
    faster: &[f64],
    memory: usize,
    stopped: &dyn Fn() -> bool,
) -> Result<Vec<f64>, CondenseError> {
    if condensed.way != Way::Held {
        return Err(CondenseError::BadInput("a part with its free motions kept"));
    }
    if force.len() != part.size() || faster.len() != condensed.kept {
        return Err(CondenseError::BadInput("the forces inside the part"));
    }
    let all: Vec<usize> = (0..condensed.kept).collect();
    let held = Held::new(part, &all, memory, stopped)?;
    let mut left = force.to_vec();
    for (x, a) in condensed.shapes.iter().zip(faster) {
        add(&mut left, -a, &times(&part.mass, x));
    }
    let mut out = held.solve(&left)?;
    let motions = condensed.shapes[condensed.kept..].iter();
    for (f, square) in motions.zip(&condensed.squares) {
        add(&mut out, -dot(f, &left) / square, f);
    }
    Ok(out)
}

/// How much too high the square of the frequency of each motion is, as a part
/// of it: `motions` are those of the part alone with nothing held, as
/// `w²` and the condensed unknowns. One step `u' = K⁻¹ M u` with the whole
/// matrices tells: what `u' K u' / u' M u'` falls below `w²` is the error,
/// near enough.
pub fn too_high(
    part: &Part,
    condensed: &Condensed,
    rigid: &[Vec<f64>],
    motions: &[(f64, Vec<f64>)],
    memory: usize,
    stopped: &dyn Fn() -> bool,
) -> Result<Vec<f64>, CondenseError> {
    let free = Free::new(part, rigid, memory, stopped)?;
    let whole = motions.iter().map(|m| condensed.whole(&m.1));
    let forces: Vec<Vec<f64>> = whole.map(|u| times(&part.mass, &u)).collect();
    let next = free.solve_all(&forces)?;
    let of = |(u, (square, _)): (&Vec<f64>, &(f64, Vec<f64>))| {
        let own = dot(u, &times(&part.stiffness, u)) / dot(u, &times(&part.mass, u));
        (square - own) / square
    };
    Ok(next.iter().zip(motions).map(of).collect())
}
