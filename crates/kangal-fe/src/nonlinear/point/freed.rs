// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sheets and bars: any law with some strains given and no stress in the
//! other directions. Design: `docs/design/nonlinear.md`, "A law of its own".

use super::{OwnLaw, PointAnswer, PointFault, PointStep};
use kangal_linsolve::{c64, never, DenseLu};

/// The directions without stress of a sheet across z, and of a bar along x.
pub const SHEET: [usize; 3] = [2, 3, 4];
pub const BAR: [usize; 5] = [1, 2, 3, 4, 5];

/// The stress left in the free directions, as a part of a thousandth of
/// Young's modulus.
const LEFT: f64 = 1e-8;
const ROUNDS: usize = 50;

/// The answer with free directions.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Freed {
    /// The strain it took, to start the next step from.
    pub strain: [f64; 6],
    /// The slope is that of the given strains alone, with zeros at the free
    /// ones.
    pub answer: PointAnswer,
    /// How often the law was asked.
    pub rounds: usize,
}

/// The answer to `step`, whose strains in the directions `free` are only a
/// guess: they become what leaves no stress there.
pub fn freed(
    law: &OwnLaw,
    step: &PointStep,
    free: &[usize],
    kept: &[f64],
    keeps: &mut [f64],
) -> Result<Freed, PointFault> {
    let about = law.about();
    let young = 9.0 * about.bulk * about.shear / (3.0 * about.bulk + about.shear);
    let mut own = PointStep {
        slope: true,
        ..*step
    };
    for rounds in 1..=ROUNDS {
        keeps.copy_from_slice(kept);
        let mut answer = law.answer(&own, kept, keeps)?;
        let slope = answer.slope.expect("asked for");
        let left = free.iter().map(|&f| answer.stress[f].abs());
        if left.fold(0.0, kangal_field::larger) <= LEFT * 1e-3 * young {
            answer.slope = match step.slope {
                true => Some(without(&slope, free)?),
                false => None,
            };
            return Ok(Freed {
                strain: own.strain,
                answer,
                rounds,
            });
        }
        let mut more: Vec<c64> = free.iter().map(|&f| real(answer.stress[f])).collect();
        solve(&slope, free, &mut more)?;
        for (&f, m) in free.iter().zip(&more) {
            own.strain[f] -= m.re;
        }
    }
    Err(PointFault::Failed(
        "no strain takes the stress out of the free directions",
    ))
}

fn real(v: f64) -> c64 {
    c64::new(v, 0.0)
}

/// Solves the rows and columns `free` of `slope` for one right side after the
/// other.
fn solve(slope: &[[f64; 6]; 6], free: &[usize], x: &mut [c64]) -> Result<(), PointFault> {
    if free.is_empty() {
        return Ok(());
    }
    let columns = free.iter().flat_map(|&c| free.iter().map(move |&r| (r, c)));
    let own = columns.map(|(r, c)| real(slope[r][c])).collect();
    let factor = DenseLu::factor(own, free.len(), &never);
    let solved = factor.and_then(|f| f.solve(x));
    solved.map_err(|_| PointFault::Failed("nothing resists in a free direction"))
}

/// `D_gg - D_gf D_ff^-1 D_fg`: the slope once the free directions follow.
fn without(slope: &[[f64; 6]; 6], free: &[usize]) -> Result<[[f64; 6]; 6], PointFault> {
    let mut out = [[0.0; 6]; 6];
    for c in (0..6).filter(|c| !free.contains(c)) {
        let mut follow: Vec<c64> = free.iter().map(|&f| real(slope[f][c])).collect();
        solve(slope, free, &mut follow)?;
        for r in (0..6).filter(|r| !free.contains(r)) {
            let part = free.iter().zip(&follow).map(|(&f, v)| slope[r][f] * v.re);
            out[r][c] = slope[r][c] - part.sum::<f64>();
        }
    }
    Ok(out)
}
