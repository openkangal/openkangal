// SPDX-License-Identifier: AGPL-3.0-or-later
//! A part bent against its warping, in rounds (docs/design/additive.md, "Bent
//! the other way"): correct, build, look at what is left, correct again. Each
//! round takes away what the build before was off by, a fixed-point iteration.

use crate::PrintError;
use glam::{DMat3, DVec3};

/// When to stop.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rounds {
    /// No point that counts may be farther off its wanted place, mm.
    pub limit: f64,
    /// Corrections at most.
    pub most: usize,
    /// So many times what is off is taken away in a round.
    pub factor: f64,
}

/// What one build gave.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Left {
    /// The largest way off the wanted place among the points that count, and
    /// the root of the mean of its square, mm.
    pub most: f64,
    pub mean: f64,
}

/// The shape to print.
#[derive(Clone, Debug, PartialEq)]
pub struct Bent {
    /// How far each point is moved from the wanted shape.
    pub moved: Vec<DVec3>,
    /// The build of the wanted shape itself, then of every corrected one.
    pub course: Vec<Left>,
    /// Which of them `moved` was built in: the one with the least left.
    pub best: usize,
    /// Nothing that counts is farther off than the limit.
    pub reached: bool,
}

/// The plate a part stays on: nothing is printed below it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Floor {
    /// The way up, of length 1.
    pub up: DVec3,
    /// How far the plate is from the origin along it.
    pub at: f64,
}

/// A point so near to the plate stands on it, mm.
const ON: f64 = 1e-6;

impl Floor {
    fn above(&self, p: DVec3) -> f64 {
        p.dot(self.up) - self.at
    }
}

/// Rounds in a row in which nothing got better before it ends.
const PATIENCE: usize = 2;

/// Takes from `ways` the turn and the shift that lay `points` with them best
/// on themselves, by the points that count: a part cut off its plate may be
/// laid down as one likes.
fn laid_down(points: &[DVec3], ways: &mut [DVec3], counts: &[bool]) {
    let own = || {
        let all = points.iter().zip(ways.iter()).zip(counts);
        all.filter(|(_, c)| **c).map(|(v, _)| v)
    };
    let count = own().count();
    if count == 0 {
        return;
    }
    let over = 1.0 / count as f64;
    let middle = own().map(|(p, _)| *p).sum::<DVec3>() * over;
    let shift = own().map(|(_, w)| *w).sum::<DVec3>() * over;
    // Small turns: the least squares give `sum (r² - r r^T) turn = sum r x w`.
    let (mut inertia, mut moment) = (DMat3::ZERO, DVec3::ZERO);
    for (p, w) in own() {
        let r = *p - middle;
        inertia += DMat3::from_diagonal(DVec3::splat(r.length_squared()))
            - DMat3::from_cols(r * r.x, r * r.y, r * r.z);
        moment += r.cross(*w);
    }
    // Points on one line do not say how it is turned about that line.
    let size = inertia.col(0).x + inertia.col(1).y + inertia.col(2).z;
    let turn = match inertia.determinant() > 1e-9 * size.powi(3) {
        true => inertia.inverse() * moment,
        false => DVec3::ZERO,
    };
    for (p, w) in points.iter().zip(ways) {
        *w -= shift + turn.cross(*p - middle);
    }
}

fn left(off: &[DVec3], counts: &[bool]) -> Result<Left, PrintError> {
    let own = || off.iter().zip(counts).filter(|(_, c)| **c).map(|(v, _)| v);
    let count = own().count();
    if count == 0 {
        return Err(PrintError::Value("a choice of faces without a point"));
    }
    if !own().all(|v| v.is_finite()) {
        return Err(PrintError::Value("the warping"));
    }
    let squares: f64 = own().map(|v| v.length_squared()).sum();
    Ok(Left {
        most: own().map(|v| v.length()).fold(0.0, kangal_field::larger),
        mean: (squares / count as f64).sqrt(),
    })
}

/// Bends the skin with these `points` until what counts of it is right.
///
/// `counts` marks the points that must fit. `floor`: the plate, when the part
/// stays on it in some places. Then no point goes below it, and those that
/// stand on it do not count: where they are cut the shape can only be finished
/// by machining. Without one the part is cut off all round, and how it lies
/// does not matter. `warps` builds the skin with the
/// points it is given and says how far each one moves; it is asked at most
/// `ask.most + 1` times.
pub fn bend_in_rounds(
    points: &[DVec3],
    counts: &[bool],
    floor: Option<Floor>,
    ask: &Rounds,
    warps: &mut dyn FnMut(usize, &[DVec3]) -> Result<Vec<DVec3>, PrintError>,
) -> Result<Bent, PrintError> {
    if !(ask.limit > 0.0 && ask.factor > 0.0 && ask.factor < 2.0) {
        return Err(PrintError::Value("the limit or the factor of the rounds"));
    }
    let stands = |p: DVec3| floor.is_some_and(|f| f.above(p) <= ON);
    let fits = points.iter().zip(counts).map(|(p, c)| *c && !stands(*p));
    let counts: &[bool] = &fits.collect::<Vec<bool>>();
    let mut moved = vec![DVec3::ZERO; points.len()];
    let mut out = Bent {
        moved: moved.clone(),
        course: Vec::new(),
        best: 0,
        reached: false,
    };
    for round in 0..=ask.most {
        let shape: Vec<DVec3> = points.iter().zip(&moved).map(|(p, m)| *p + *m).collect();
        let ways = warps(round, &shape)?;
        // Where the points end up, from where they are wanted.
        let mut off: Vec<DVec3> = moved.iter().zip(&ways).map(|(m, w)| *m + *w).collect();
        if floor.is_none() {
            laid_down(points, &mut off, counts);
        }
        let now = left(&off, counts)?;
        out.course.push(now);
        if round == 0 || now.most < out.course[out.best].most {
            out.best = round;
            out.moved.clone_from(&moved);
        }
        if now.most <= ask.limit {
            out.reached = true;
            break;
        }
        if round >= out.best + PATIENCE {
            break;
        }
        for ((m, o), p) in moved.iter_mut().zip(&off).zip(points) {
            *m -= *o * ask.factor;
            if let Some(f) = floor {
                *m -= f.up * f.above(*p + *m).min(0.0);
            }
        }
    }
    Ok(out)
}
