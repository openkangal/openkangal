// SPDX-License-Identifier: AGPL-3.0-or-later
//! A V-cycle over ever coarser grids, as the preconditioner of the
//! iteration in [`super::solve`]. On each grid Chebyshev polynomials of the
//! stiffness take out the short waves (Adams, Brezina, Hu and Tuminaro,
//! "Parallel multigrid smoothing", 2003); the coarsest is solved directly.

use super::coarse::{Fine, Source};
use super::cubes::Cubes;
use super::stencil::{sparse, Stencil};
use super::transfer::Step;
use super::ElasticError;
use kangal_linsolve::Cholesky;
use kangal_voxel::threads;

/// Grids are made coarser down to this many displacements.
const SMALL: usize = 4000;
/// The polynomial's degree.
const DEGREE: usize = 2;
/// The part of the spectrum the smoother takes care of: from the largest
/// value down to it over this.
const SPREAD: f64 = 8.0;
/// Steps that find the largest value, and what they may miss.
const POWER_STEPS: usize = 14;
const POWER_MARGIN: f64 = 1.1;

/// A stiffness on one of the grids.
enum Stiffness<'a> {
    Cubes(Cubes<'a, f32>),
    Stencil(Stencil),
}

struct Level<'a> {
    stiffness: Stiffness<'a>,
    /// One over the diagonal; 0 for what is held or not there.
    inverse: Vec<f32>,
    /// The largest value of the stiffness over its diagonal.
    largest: f64,
    down: Step,
}

impl Level<'_> {
    fn apply(&self, x: &[f32], y: &mut [f32]) {
        match &self.stiffness {
            Stiffness::Cubes(k) => k.apply(x, y),
            Stiffness::Stencil(k) => k.apply(x, y),
        }
        // What the supports take must not reach the coarser grids: the cycle
        // would no longer be symmetric and the iteration would stall.
        threads::light(y, PIECE, |n, piece| {
            for (y, d) in piece.iter_mut().zip(&self.inverse[n * PIECE..]) {
                if *d == 0.0 {
                    *y = 0.0;
                }
            }
        });
    }

    fn size(&self) -> usize {
        self.inverse.len()
    }

    /// The largest value of `D⁻¹ K` by power iteration from a fixed start.
    fn find_largest(&mut self) {
        let n = self.size();
        // Short waves of all lengths.
        let mut x: Vec<f32> = (0..n)
            .map(|i| {
                if self.inverse[i] == 0.0 {
                    0.0
                } else {
                    ((i * 7919 % 1009) as f32) / 504.0 - 1.0
                }
            })
            .collect();
        let mut y = vec![0f32; n];
        let mut found = 1.0;
        for _ in 0..POWER_STEPS {
            self.apply(&x, &mut y);
            for (y, d) in y.iter_mut().zip(&self.inverse) {
                *y *= d;
            }
            let size = largest_of(&y);
            if size == 0.0 {
                break;
            }
            // Rayleigh quotient in the norm of the diagonal.
            let (mut top, mut below) = (0.0f64, 0.0f64);
            for ((x, y), d) in x.iter().zip(&y).zip(&self.inverse) {
                if *d > 0.0 {
                    top += f64::from(*x) * f64::from(*y) / f64::from(*d);
                    below += f64::from(*x) * f64::from(*x) / f64::from(*d);
                }
            }
            found = top / below;
            for (x, y) in x.iter_mut().zip(&y) {
                *x = y / size;
            }
        }
        self.largest = POWER_MARGIN * found;
    }
}

fn largest_of(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |m, v| m.max(v.abs()))
}

/// Vectors of one grid, used again in every cycle.
struct Room {
    right: Vec<f32>,
    x: Vec<f32>,
    left: Vec<f32>,
    step: Vec<f32>,
    product: Vec<f32>,
}

impl Room {
    fn new(n: usize) -> Room {
        let v = || vec![0f32; n];
        Room {
            right: v(),
            x: v(),
            left: v(),
            step: v(),
            product: v(),
        }
    }
}

pub(crate) struct Multigrid<'a> {
    levels: Vec<Level<'a>>,
    coarsest: Cholesky,
    rooms: Vec<Room>,
}

impl<'a> Multigrid<'a> {
    /// The grids under `fine`, whose stiffness and its diagonal are `cubes`
    /// and `diagonal`.
    pub fn new(
        fine: &Fine,
        cubes: Cubes<'a, f32>,
        diagonal: Vec<f32>,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Multigrid<'a>, ElasticError> {
        let mut levels: Vec<Level<'a>> = Vec::new();
        let mut finest = Some((cubes, diagonal));
        let mut source = Source::fine(fine);
        let mut lattice = fine.lattice;
        while let Some(down) = Step::from(lattice).filter(|_| lattice.size() > SMALL) {
            if stopped() {
                return Err(ElasticError::Stopped);
            }
            let (stiffness, diagonal) = match finest.take() {
                Some((cubes, diagonal)) => (Stiffness::Cubes(cubes), diagonal),
                None => {
                    let made = Stencil::assemble(lattice, |at| source.matrix(at));
                    let diagonal = made.diagonal();
                    (Stiffness::Stencil(made), diagonal)
                }
            };
            let mut level = Level {
                stiffness,
                inverse: inverse(diagonal),
                largest: 0.0,
                down,
            };
            level.find_largest();
            levels.push(level);
            source = source.coarser(fine, &down);
            lattice = down.coarse;
        }
        let k = sparse(lattice, |at| source.matrix(at));
        let coarsest = Cholesky::factor(&k).map_err(|_| ElasticError::NotHeld)?;
        let rooms = levels.iter().map(|l| Room::new(l.size())).collect();
        Ok(Multigrid {
            levels,
            coarsest,
            rooms,
        })
    }

    /// `z ≈ K⁻¹ r`. The map is linear and symmetric.
    pub fn cycle(&mut self, r: &[f64], z: &mut [f64]) -> Result<(), ElasticError> {
        let Some(first) = self.rooms.first_mut() else {
            z.copy_from_slice(&self.solve_coarsest(r)?);
            return Ok(());
        };
        copy(&mut first.right, |i| r[i] as f32);
        for n in 0..self.levels.len() {
            let (own, below) = self.rooms.split_at_mut(n + 1);
            let room = &mut own[n];
            smooth_from_zero(&self.levels[n], room);
            if let Some(next) = below.first_mut() {
                self.levels[n].down.down(&room.left, &mut next.right);
            }
        }
        let last = self.levels.len() - 1;
        let mut coarse = vec![0f32; self.coarsest.size()];
        self.levels[last]
            .down
            .down(&self.rooms[last].left, &mut coarse);
        let wide: Vec<f64> = coarse.iter().map(|v| f64::from(*v)).collect();
        for (o, v) in coarse.iter_mut().zip(self.solve_coarsest(&wide)?) {
            *o = v as f32;
        }
        for n in (0..self.levels.len()).rev() {
            let (own, below) = self.rooms.split_at_mut(n + 1);
            let correction = below.first().map_or(&coarse, |b| &b.x);
            smooth_again(&self.levels[n], &mut own[n], correction);
        }
        let x = &self.rooms[0].x;
        copy(z, |i| f64::from(x[i]));
        Ok(())
    }

    fn solve_coarsest(&self, r: &[f64]) -> Result<Vec<f64>, ElasticError> {
        self.coarsest.solve(r).map_err(|_| ElasticError::NotHeld)
    }
}

fn inverse(mut diagonal: Vec<f32>) -> Vec<f32> {
    for d in &mut diagonal {
        *d = if *d > 0.0 { 1.0 / *d } else { 0.0 };
    }
    diagonal
}

/// Values handed to a thread at once.
const PIECE: usize = 1 << 15;

/// `out[i] = f(i)`.
fn copy<T: Send>(out: &mut [T], f: impl Fn(usize) -> T + Sync) {
    threads::light(out, PIECE, |n, piece| {
        for (i, o) in piece.iter_mut().enumerate() {
            *o = f(n * PIECE + i);
        }
    });
}

/// `out[i] += f(i)`.
fn add(out: &mut [f32], f: impl Fn(usize) -> f32 + Sync) {
    threads::light(out, PIECE, |n, piece| {
        for (i, o) in piece.iter_mut().enumerate() {
            *o += f(n * PIECE + i);
        }
    });
}

/// From `x = 0` towards the solution for `right`; `left` is what remains.
fn smooth_from_zero(level: &Level, room: &mut Room) {
    room.x.fill(0.0);
    let right = &room.right;
    copy(&mut room.left, |i| right[i]);
    smooth(level, room, true);
}

/// Adds the correction of the coarser grid and smooths once more.
fn smooth_again(level: &Level, room: &mut Room, correction: &[f32]) {
    level.down.add_up(correction, &mut room.x);
    // What was held stays.
    let inverse = &level.inverse;
    threads::light(&mut room.x, PIECE, |n, piece| {
        for (x, d) in piece.iter_mut().zip(&inverse[n * PIECE..]) {
            if *d == 0.0 {
                *x = 0.0;
            }
        }
    });
    level.apply(&room.x, &mut room.product);
    let (right, product) = (&room.right, &room.product);
    copy(&mut room.left, |i| right[i] - product[i]);
    smooth(level, room, false);
}

/// Chebyshev steps; `left` is brought up to date after the last one only
/// when it is needed.
fn smooth(level: &Level, room: &mut Room, left_after: bool) {
    let least = level.largest / SPREAD;
    let middle = 0.5 * (level.largest + least);
    let half = 0.5 * (level.largest - least);
    let sigma = middle / half;
    let mut rho = 1.0 / sigma;
    for n in 0..DEGREE {
        let (left, inverse) = (&room.left, &level.inverse);
        let (keep, take) = if n == 0 {
            (0.0, (1.0 / middle) as f32)
        } else {
            let next = 1.0 / (2.0 * sigma - rho);
            let factors = ((next * rho) as f32, (2.0 * next / half) as f32);
            rho = next;
            factors
        };
        threads::light(&mut room.step, PIECE, |n, piece| {
            for (i, s) in piece.iter_mut().enumerate() {
                let i = n * PIECE + i;
                *s = keep * *s + take * inverse[i] * left[i];
            }
        });
        let step = &room.step;
        add(&mut room.x, |i| step[i]);
        if left_after || n + 1 < DEGREE {
            level.apply(&room.step, &mut room.product);
            let product = &room.product;
            add(&mut room.left, |i| -product[i]);
        }
    }
}
