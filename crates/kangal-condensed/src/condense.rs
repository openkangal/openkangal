// SPDX-License-Identifier: AGPL-3.0-or-later
//! A part brought down to its kept numbers and a few motions: `u = T q`,
//! `Kc = T' K T`, `Mc = T' M T`.
//!
//! * [`Way::Held`]: how the part follows each kept number, and its lowest
//!   motions while all of them are held (R. R. Craig, M. Bampton, Coupling of
//!   Substructures for Dynamic Analyses, AIAA Journal 6, 1968). Exact at rest.
//! * [`Way::Free`]: its lowest motions with nothing held, those as a whole
//!   among them, and what all the others do at rest under forces at the kept
//!   places, turned so that the kept numbers themselves are unknowns.

use crate::free::Free;
use crate::held::{beside, Held};
use crate::part::{add, dot, mixed, times};
use crate::{CondenseError, Full, Part};
use kangal_linsolve::{largest_pairs, DenseCholesky, Pencil, SolveError};

/// Which motions the part keeps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Way {
    /// Those with the kept places held.
    #[default]
    Held,
    /// Those with nothing held: for a part that hangs softly, or whose free
    /// motions were measured.
    Free,
}

/// How many of them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Motions {
    Count(usize),
    /// All up to this circular frequency; twice the highest one wanted is a
    /// good start.
    UpTo(f64),
}

#[derive(Clone, Copy)]
pub struct Request<'a> {
    pub way: Way,
    pub motions: Motions,
    /// The motions of the part as a whole, over its unknowns: needed for
    /// [`Way::Free`].
    pub rigid: &'a [Vec<f64>],
    /// Forces on the unknowns whose answer at rest is to be kept: loads that
    /// act inside the part.
    pub loads: &'a [Vec<f64>],
    /// Bytes the factor may take.
    pub memory: usize,
    pub stopped: &'a dyn Fn() -> bool,
}

/// A condensed part. Its unknowns are the kept numbers, then the size of each
/// motion, then that of each load's shape.
#[derive(Clone, Debug)]
pub struct Condensed {
    pub way: Way,
    /// So many of the unknowns are kept numbers.
    pub kept: usize,
    pub stiffness: Full,
    pub mass: Full,
    /// The squares of the circular frequencies of the motions; 0 for one as a
    /// whole.
    pub squares: Vec<f64>,
    /// That of the first motion that was left out; `None`: there is none.
    pub left_out: Option<f64>,
    /// The columns of `T`.
    pub shapes: Vec<Vec<f64>>,
}

/// More motions than this are not kept, whatever was asked for.
const MOST: usize = 200;
/// The first look for the motions up to a frequency.
const LOOK: usize = 10;

type Found = (Vec<(f64, Vec<f64>)>, Option<f64>);

/// The lowest motions of `p` beside `known`, and the first one left out.
fn lowest(
    p: &impl Pencil,
    known: &[Vec<f64>],
    motions: Motions,
    stopped: &dyn Fn() -> bool,
) -> Result<Found, CondenseError> {
    let (mut count, limit) = match motions {
        Motions::Count(n) => (n, f64::INFINITY),
        Motions::UpTo(w) if w >= 0.0 && w.is_finite() => (LOOK, w * w),
        Motions::UpTo(_) => return Err(CondenseError::BadInput("the highest frequency")),
    };
    if count > MOST {
        return Err(CondenseError::BadInput(
            "the number of motions, 200 at most,",
        ));
    }
    loop {
        // One more tells what is left out.
        let pairs = largest_pairs(p, known, count + 1, stopped)?;
        let most = pairs.first().map_or(0.0, |q| q.theta);
        // What is held or has no mass does not move at all.
        let moving = pairs.into_iter().filter(|q| q.theta > 1e-14 * most);
        let mut all: Vec<(f64, Vec<f64>)> = moving.map(|q| (1.0 / q.theta, q.vector)).collect();
        let complete = all.len() <= count;
        let beyond = all.iter().position(|m| m.0 > limit);
        if complete || beyond.is_some() || limit.is_infinite() || count == MOST {
            let cut = beyond.unwrap_or(count).min(count).min(all.len());
            let left_out = all.get(cut).map(|m| m.0);
            all.truncate(cut);
            return Ok((all, left_out));
        }
        count = (2 * count).min(MOST);
    }
}

/// `motions` once more through the solution, so that what is held is held to
/// rounding, of length 1 in the mass.
fn cleaned(
    p: &impl Pencil,
    part: &Part,
    known: &[Vec<f64>],
    motions: Vec<(f64, Vec<f64>)>,
) -> Result<Vec<(f64, Vec<f64>)>, CondenseError> {
    if motions.is_empty() {
        return Ok(motions);
    }
    let forces: Vec<Vec<f64>> = motions.iter().map(|m| times(&part.mass, &m.1)).collect();
    let vectors = beside(part, known, p.solve_all(&forces)?);
    if vectors.len() != motions.len() {
        return Err(CondenseError::Solve("two motions are the same".into()));
    }
    let of = |v: Vec<f64>| (dot(&v, &times(&part.stiffness, &v)), v);
    Ok(vectors.into_iter().map(of).collect())
}

/// Brings `part` down.
pub fn condense(part: &Part, request: &Request) -> Result<Condensed, CondenseError> {
    part.check()?;
    if request.loads.iter().any(|f| f.len() != part.size()) {
        return Err(CondenseError::BadInput("a load inside the part"));
    }
    match request.way {
        Way::Held => by_held(part, request),
        Way::Free => by_free(part, request),
    }
}

fn by_held(part: &Part, request: &Request) -> Result<Condensed, CondenseError> {
    let all: Vec<usize> = (0..part.kept.nrows).collect();
    let held = Held::new(part, &all, request.memory, request.stopped)?;
    let (motions, left_out) = lowest(&held, &[], request.motions, request.stopped)?;
    let motions = cleaned(&held, part, &[], motions)?;
    let (squares, own): (Vec<f64>, Vec<Vec<f64>>) = motions.into_iter().unzip();
    let loads = match request.loads {
        [] => Vec::new(),
        loads => beside(part, &own, held.solve_all(loads)?),
    };
    let mut shapes = held.follows();
    shapes.extend(own);
    shapes.extend(loads);
    Ok(Condensed::of(part, Way::Held, squares, left_out, shapes))
}

fn by_free(part: &Part, request: &Request) -> Result<Condensed, CondenseError> {
    let free = Free::new(part, request.rigid, request.memory, request.stopped)?;
    let (motions, left_out) = lowest(&free, &free.rigid, request.motions, request.stopped)?;
    let motions = cleaned(&free, part, &free.rigid, motions)?;
    let (own_squares, own): (Vec<f64>, Vec<Vec<f64>>) = motions.into_iter().unzip();
    // What the motions left out do at rest under `forces`.
    let rest = |forces: &[Vec<f64>]| -> Result<Vec<Vec<f64>>, SolveError> {
        let mut out = free.solve_all(forces)?;
        for (x, f) in out.iter_mut().zip(forces) {
            for (square, m) in own_squares.iter().zip(&own) {
                add(x, -dot(m, f) / square, m);
            }
        }
        Ok(out)
    };
    let count = part.kept.nrows;
    let pushes: Vec<Vec<f64>> = (0..count).map(|r| part.push(r)).collect();
    let still = rest(&pushes)?;
    // At the kept places themselves; lengths and angles made alike.
    let at: Vec<Vec<f64>> = still.iter().map(|y| times(&part.kept, y)).collect();
    let scale: Vec<f64> = (0..count).map(|i| at[i][i].sqrt().recip()).collect();
    if !scale.iter().all(|s| s.is_finite()) {
        return Err(CondenseError::Tied);
    }
    let even = (0..count * count).map(|k| {
        let (i, j) = (k % count, k / count);
        0.5 * scale[i] * (at[j][i] + at[i][j]) * scale[j]
    });
    let small = DenseCholesky::factor(even.collect(), count, request.stopped);
    let small = small.map_err(|e| match e {
        SolveError::NotPositiveDefinite => CondenseError::Tied,
        other => other.into(),
    })?;
    let follows = (0..count).map(|j| {
        let mut by = vec![0.0; count];
        by[j] = scale[j];
        small.solve(&mut by);
        by.iter_mut().zip(&scale).for_each(|(b, s)| *b *= s);
        mixed(&still, &by, part.size())
    });
    let mut shapes: Vec<Vec<f64>> = follows.collect();
    // The rest without what it does at the kept places.
    let inner = |mut v: Vec<f64>, follows: &[Vec<f64>]| {
        let by = times(&part.kept, &v);
        for (f, by) in follows.iter().zip(&by) {
            add(&mut v, -by, f);
        }
        v
    };
    let swinging = free.rigid.iter().chain(&own).cloned();
    let swinging: Vec<Vec<f64>> = swinging.map(|v| inner(v, &shapes)).collect();
    let loads = match request.loads {
        [] => Vec::new(),
        loads => rest(loads)?
            .into_iter()
            .map(|v| inner(v, &shapes))
            .collect(),
    };
    let loads = beside(part, &[], loads);
    shapes.extend(swinging);
    shapes.extend(loads);
    let squares = vec![0.0; free.rigid.len()].into_iter().chain(own_squares);
    Ok(Condensed::of(
        part,
        Way::Free,
        squares.collect(),
        left_out,
        shapes,
    ))
}

impl Condensed {
    fn of(
        part: &Part,
        way: Way,
        squares: Vec<f64>,
        left_out: Option<f64>,
        shapes: Vec<Vec<f64>>,
    ) -> Condensed {
        Condensed {
            way,
            kept: part.kept.nrows,
            stiffness: Full::between(&shapes, &part.stiffness),
            mass: Full::between(&shapes, &part.mass),
            squares,
            left_out,
            shapes,
        }
    }

    /// The number of its unknowns.
    pub fn size(&self) -> usize {
        self.shapes.len()
    }

    /// The part in all its unknowns when the condensed ones are `q`.
    pub fn whole(&self, q: &[f64]) -> Vec<f64> {
        let size = self.shapes.first().map_or(0, Vec::len);
        mixed(&self.shapes, q, size)
    }
}
