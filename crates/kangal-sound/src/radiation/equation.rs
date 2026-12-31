// SPDX-License-Identifier: AGPL-3.0-or-later
//! The integral equation on the skin. Of its two forms, for the pressure and
//! for its slope, each alone fails at the resonances of the space inside the
//! skin, which has nothing to do with the sound outside; their sum with an
//! imaginary factor never does (A. J. Burton and G. F. Miller, Proc. R. Soc.
//! London A 323 (1971) 201). Design: `docs/design/sound.md`, "Into the open".

use super::compressed;
use super::influence::{influence, Influence};
use super::skin::{Around, Skin};
use crate::{Medium, SoundError};
use kangal_field::vec3::V3;
use kangal_linsolve::{c64, in_parallel, DenseLu};
use std::f64::consts::TAU;

const J: c64 = c64 { re: 0.0, im: 1.0 };
/// Rows filled at once.
const ROWS: usize = 32;

/// What piece `j` of the skin and its image do at `x`.
pub(super) fn with_image(skin: &Skin, j: usize, x: V3, n: V3, k: f64) -> Influence {
    let piece = &skin.pieces[j];
    let mut out = influence(piece, x, n, k);
    if let Some((plane, sign)) = &skin.mirror {
        let other = influence(piece, plane.image(x), plane.turned(n), k);
        out.add(*sign, &other);
    }
    out
}

/// The weight of the second form of the equation. `j / k` is the usual one
/// and keeps the equation at its best for short waves. For long ones the
/// first form is the more exact. The part of the pressure in step with the
/// velocity, which carries the sound away, is smaller there than the other
/// one by `ka`, and the error of the second form, times `j`, falls on it: the
/// weight has to go to zero by more than one power of `k`, or the power stays
/// some per cent too large however long the wave. No space inside rings below
/// `ka` of 4 (a cube at 4.7, a ball at 5.4, `radius` being that of the box).
fn coupling(k: f64, radius: f64) -> c64 {
    let x2 = (0.5 * k * radius).powi(2);
    J * ((x2 / (1.0 + x2)).powi(2) / k)
}

/// With more pieces than this the matrix is kept as short sums.
const FULL: usize = 4000;

/// The pressures on the pieces of the skin for each of the `velocities`, one
/// value for each piece, at one frequency.
pub fn pressures(
    skin: &Skin,
    medium: &Medium,
    velocities: &[Vec<c64>],
    frequency: f64,
    stopped: &dyn Fn() -> bool,
) -> Result<Vec<Vec<c64>>, SoundError> {
    pressures_with(skin, medium, velocities, frequency, FULL, stopped)
}

/// [`pressures`] with a full matrix for up to `full` pieces.
fn pressures_with(
    skin: &Skin,
    medium: &Medium,
    velocities: &[Vec<c64>],
    frequency: f64,
    full: usize,
    stopped: &dyn Fn() -> bool,
) -> Result<Vec<Vec<c64>>, SoundError> {
    medium.check()?;
    let n = skin.pieces.len();
    if !(frequency > 0.0 && frequency.is_finite()) {
        return Err(SoundError::BadValue("a frequency".into()));
    }
    let good = |v: &Vec<c64>| v.len() == n && v.iter().all(|v| v.is_finite());
    if !velocities.iter().all(good) {
        return Err(SoundError::BadValue("the velocity of the skin".into()));
    }
    if velocities.is_empty() {
        return Ok(Vec::new());
    }
    let w = TAU * frequency;
    let k = w / medium.speed;
    // The slope of the pressure along the normals.
    let slope = -J * w * medium.density;
    let in_wall = skin.around == Around::InWall;
    let weight = coupling(k, skin.radius);
    // The factors of the pressure and of the velocity of piece `j` in the
    // equation of piece `i`.
    let entry = |i: usize, j: usize| {
        let own = &skin.pieces[i];
        let on = with_image(skin, j, own.centre, own.normal, k);
        let half = if i == j { 0.5 } else { 0.0 };
        [
            half - on.double + weight * on.hyper,
            (weight * (half + on.adjoint) - on.single) * slope,
        ]
    };
    if !in_wall && n > full {
        return compressed::solve(skin, &entry, velocities, stopped);
    }
    let sides = velocities.len();
    let mut right = vec![c64::default(); n * sides];
    let mut matrix = Vec::new();
    if !in_wall {
        let size = n.checked_mul(n).ok_or(SoundError::TooLarge)?;
        (matrix.try_reserve_exact(size)).map_err(|_| SoundError::TooLarge)?;
        matrix.resize(size, c64::default());
    }
    let row = |i: usize, mut left: Option<&mut [c64]>, right: &mut [c64]| {
        for j in 0..n {
            let by = match &mut left {
                // The source twice, as before a wall.
                None => {
                    let own = &skin.pieces[i];
                    with_image(skin, j, own.centre, own.normal, k).single * slope * -2.0
                }
                Some(left) => {
                    let [pressure, velocity] = entry(i, j);
                    left[j] = pressure;
                    velocity
                }
            };
            for (r, v) in right.iter_mut().zip(velocities) {
                *r += by * v[j];
            }
        }
    };
    // Rows of the right side lie together, one value for each velocity.
    let rights = right.chunks_mut(ROWS * sides);
    let mut pieces: Vec<(usize, &mut [c64], &mut [c64])> = Vec::new();
    if in_wall {
        pieces.extend(rights.enumerate().map(|(i, r)| (i, Default::default(), r)));
    } else {
        let lefts = matrix.chunks_mut(ROWS * n);
        pieces.extend(lefts.zip(rights).enumerate().map(|(i, (l, r))| (i, l, r)));
    }
    // In batches, with a question between them.
    let mut pieces = pieces.into_iter().peekable();
    while pieces.peek().is_some() {
        if stopped() {
            return Err(SoundError::Stopped);
        }
        let batch: Vec<_> = pieces.by_ref().take(64).collect();
        in_parallel(batch, |(first, left, right)| {
            let mut lefts = left.chunks_mut(n);
            for (i, right) in right.chunks_mut(sides).enumerate() {
                row(first * ROWS + i, lefts.next(), right);
            }
        });
    }
    // One velocity after the other.
    let mut out: Vec<Vec<c64>> = (0..sides)
        .map(|s| right.iter().skip(s).step_by(sides).copied().collect())
        .collect();
    if !in_wall {
        // The solver wants columns.
        for i in 0..n {
            for j in 0..i {
                matrix.swap(i * n + j, j * n + i);
            }
        }
        let factor = DenseLu::factor(matrix, n, stopped)?;
        for p in &mut out {
            factor.solve(p)?;
        }
    }
    Ok(out)
}

/// `of` of every number below `count`, on several threads, in order.
pub(super) fn map<R: Send>(count: usize, of: impl Fn(usize) -> R + Sync) -> Vec<R> {
    let mut out: Vec<Option<R>> = (0..count).map(|_| None).collect();
    let pieces = out.chunks_mut(16).enumerate().collect();
    in_parallel(pieces, |(first, own): (usize, &mut [Option<R>])| {
        for (i, o) in own.iter_mut().enumerate() {
            *o = Some(of(first * 16 + i));
        }
    });
    out.into_iter().flatten().collect()
}

#[cfg(test)]
#[path = "equation_tests.rs"]
mod tests;
