// SPDX-License-Identifier: AGPL-3.0-or-later
//! Waves in a cell that repeats without an end (docs/design/even-cell.md,
//! "Waves that do not pass"): from cell to cell a wave differs by a phase only
//! (Bloch), so one cell tells all of them. Between two of its curves there can
//! be frequencies no wave has: they do not pass.

use crate::even_cell::{cut, CellError};
use glam::DVec3;
use kangal_implicit::Tape;
use kangal_linsolve::{largest_pairs, Analysis, Cholesky, Coo, Csr, Pencil, SolveError};
use kangal_topology::elastic::stiffness::{cube_stiffness, Matrix24};
use kangal_topology::elastic::Matrix6;
use std::f64::consts::{PI, TAU};
use std::fmt;

/// What the cubes of a cell are made of.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Waving {
    /// Stiffness, MPa, and density, t/mm³, of the solid.
    pub solid: (Matrix6, f64),
    /// Of what is in the gaps; none: nothing.
    pub filler: Option<(Matrix6, f64)>,
}

/// Frequencies between which no wave runs in any direction looked at, Hz.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stop {
    /// So many curves lie below it.
    pub above: usize,
    pub from: f64,
    pub to: f64,
}

/// How a cell is looked at.
#[derive(Clone, Copy, Debug)]
pub struct Look<'a> {
    /// Cubes along its shortest side.
    pub voxels: usize,
    /// mm for a length of 1 of the cell.
    pub scale: f64,
    /// Along these legs of phases, with so many places on each.
    pub path: &'a [[f64; 3]],
    pub steps: usize,
    /// So many curves, from the lowest on.
    pub count: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Bands {
    /// Places on the way, 0 to 1 for each leg.
    pub at: Vec<f64>,
    /// For each place the lowest frequencies, Hz, rising.
    pub frequencies: Vec<Vec<f64>>,
    pub stops: Vec<Stop>,
    /// Cubes along the shortest side.
    pub voxels: usize,
}

#[derive(Debug, PartialEq)]
pub enum WavingError {
    Cell(CellError),
    Solve(SolveError),
}

impl fmt::Display for WavingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WavingError::Cell(e) => e.fmt(f),
            WavingError::Solve(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for WavingError {}

impl From<SolveError> for WavingError {
    fn from(e: SolveError) -> WavingError {
        WavingError::Solve(e)
    }
}

/// A cube filled less than this counts as a gap: its light rest would shake by
/// itself.
const EMPTY: f32 = 0.05;
/// A stop narrower than this part of its frequency is none.
const NARROW: f64 = 1e-3;

/// The ways to look along, as corners of the block of all waves in phases per
/// side of the cell. `cubic`: the three sides of the cell are alike, so a
/// quarter of the ways tells all.
pub fn path_of(cubic: bool) -> &'static [[f64; 3]] {
    const NONE: [f64; 3] = [0.0; 3];
    const X: [f64; 3] = [PI, 0.0, 0.0];
    const M: [f64; 3] = [PI, PI, 0.0];
    const ALL: [f64; 3] = [PI; 3];
    const Y: [f64; 3] = [0.0, PI, 0.0];
    const Z: [f64; 3] = [0.0, 0.0, PI];
    const U: [f64; 3] = [PI, 0.0, PI];
    const T: [f64; 3] = [0.0, PI, PI];
    match cubic {
        true => &[NONE, X, M, ALL, NONE],
        false => &[NONE, X, M, Y, NONE, Z, U, ALL, T, Z],
    }
}

/// The cell as cubes with a stuff each.
struct Cubes {
    dims: [usize; 3],
    /// Side of a cube, mm.
    side: f64,
    /// For each cube the solid part; none: nothing is there.
    parts: Vec<Option<f64>>,
    /// The number of each node that something holds.
    number: Vec<Option<u32>>,
    nodes: usize,
    solid: (Matrix24, f64),
    filler: Option<(Matrix24, f64)>,
}

/// The corners a cube has, and by how many cells each lies further on.
type Corner = (usize, [f64; 3]);

impl Cubes {
    fn new(dims: [usize; 3], side: f64, own: &[f32], of: &Waving) -> Cubes {
        let is_gap = |v: f32| of.filler.is_none() && v < EMPTY;
        let part = |v: &f32| (!is_gap(*v)).then_some(f64::from(*v));
        let mut out = Cubes {
            dims,
            side,
            parts: own.iter().map(part).collect(),
            number: vec![None; own.len()],
            nodes: 0,
            solid: (cube_stiffness(&of.solid.0), of.solid.1),
            filler: of.filler.map(|(c, density)| (cube_stiffness(&c), density)),
        };
        for e in 0..own.len() {
            if out.parts[e].is_none() {
                continue;
            }
            for (n, _) in out.corners(e) {
                if out.number[n].is_none() {
                    out.number[n] = Some(out.nodes as u32);
                    out.nodes += 1;
                }
            }
        }
        out
    }

    fn corners(&self, e: usize) -> [Corner; 8] {
        let [nx, ny, _] = self.dims;
        let at = [e % nx, e / nx % ny, e / (nx * ny)];
        std::array::from_fn(|a| {
            let to = [0, 1, 2].map(|i| at[i] + (a >> i & 1));
            let own = [0, 1, 2].map(|i| to[i] % self.dims[i]);
            let over = [0, 1, 2].map(|i| (to[i] / self.dims[i]) as f64);
            (own[0] + nx * (own[1] + ny * own[2]), over)
        })
    }

    /// Stiffness and mass for waves that change by `phase` from cell to cell:
    /// matrices of complex numbers, written as real ones of twice the size.
    fn matrices(&self, phase: [f64; 3]) -> (Csr, Csr) {
        let half = 3 * self.nodes;
        let (mut k, mut m) = (Coo::new(2 * half, 2 * half), Coo::new(2 * half, 2 * half));
        for (e, part) in self.parts.iter().enumerate() {
            let Some(part) = *part else { continue };
            let corners = self.corners(e).map(|(n, over)| {
                let turn: f64 = (0..3).map(|i| over[i] * phase[i]).sum();
                (self.number[n].unwrap_or(0) as usize, over, turn)
            });
            let mut density = part * self.solid.1;
            if let Some(filler) = &self.filler {
                density += (1.0 - part) * filler.1;
            }
            let stiff = |r: usize, c: usize| {
                let rest = self
                    .filler
                    .as_ref()
                    .map_or(0.0, |f| (1.0 - part) * f.0[r][c]);
                self.side * (part * self.solid.0[r][c] + rest)
            };
            for (a, (n, over, turn)) in corners.iter().enumerate() {
                for (b, (o, further, other)) in corners.iter().enumerate() {
                    let (s, c) = (other - turn).sin_cos();
                    let put = |to: &mut Coo, r: usize, q: usize, v: f64| {
                        let (r, q) = (3 * n + r, 3 * o + q);
                        to.push(r, q, c * v);
                        to.push(r + half, q + half, c * v);
                        // For every phase the same places, zero or not.
                        if over != further {
                            to.push(r, q + half, -s * v);
                            to.push(r + half, q, s * v);
                        }
                    };
                    let shared = density * self.side.powi(3) * shared(a, b);
                    for r in 0..3 {
                        for q in 0..3 {
                            put(&mut k, r, q, stiff(3 * a + r, 3 * b + q));
                        }
                        put(&mut m, r, r, shared);
                    }
                }
            }
        }
        (k.to_csr(), m.to_csr())
    }

    /// The fastest wave a stuff can carry, mm/s.
    fn speed(&self, of: &Waving) -> f64 {
        let own = |(c, density): &(Matrix6, f64)| (c[0][0] / density).sqrt();
        let other = of.filler.as_ref().map_or(0.0, own);
        own(&of.solid).max(other)
    }
}

/// The part of the mass of a cube that corners `a` and `b` share.
fn shared(a: usize, b: usize) -> f64 {
    let along = |axis: usize| {
        if (a ^ b) >> axis & 1 == 0 {
            1.0 / 3.0
        } else {
            1.0 / 6.0
        }
    };
    along(0) * along(1) * along(2)
}

struct Shaking {
    factor: Cholesky,
    mass: Csr,
}

impl Pencil for Shaking {
    fn size(&self) -> usize {
        self.mass.nrows
    }

    fn solve(&self, b: &[f64]) -> Result<Vec<f64>, SolveError> {
        self.factor.solve(b)
    }

    fn solve_all(&self, b: &[Vec<f64>]) -> Result<Vec<Vec<f64>>, SolveError> {
        self.factor.solve_all(b)
    }

    fn mass(&self, x: &[f64], y: &mut [f64]) {
        for (r, y) in y.iter_mut().enumerate() {
            let row = self.mass.indptr[r]..self.mass.indptr[r + 1];
            let own = self.mass.indices[row.clone()].iter();
            let own = own.zip(&self.mass.vals[row]);
            *y = own.map(|(c, v)| v * x[*c as usize]).sum();
        }
    }
}

/// The `count` lowest frequencies for a phase, Hz.
fn lowest(
    cubes: &Cubes,
    order: &mut Option<Analysis>,
    phase: [f64; 3],
    count: usize,
    shift: f64,
    stopped: &dyn Fn() -> bool,
) -> Result<Vec<f64>, SolveError> {
    let (k, mass) = cubes.matrices(phase);
    // Shifted, so that a cell that moves as a whole can be solved too.
    let mut moved = mass.clone();
    moved.vals.iter_mut().for_each(|v| *v *= shift);
    let whole = k.sum(&moved);
    if order.is_none() {
        *order = Some(Analysis::of(&whole)?);
    }
    let Some(order) = order else {
        return Err(SolveError::Shape);
    };
    let shaking = Shaking {
        factor: order.factor(&whole, stopped)?,
        mass,
    };
    // Written with real numbers each wave comes twice.
    let pairs = largest_pairs(&shaking, &[], 2 * count, stopped)?;
    let mut all: Vec<f64> = pairs
        .iter()
        .map(|p| (1.0 / p.theta - shift).max(0.0).sqrt() / TAU)
        .collect();
    all.sort_by(f64::total_cmp);
    Ok(all.into_iter().step_by(2).collect())
}

/// What no curve crosses.
fn stops(frequencies: &[Vec<f64>]) -> Vec<Stop> {
    let count = frequencies.iter().map(Vec::len).min().unwrap_or(0);
    let of = |n: usize| frequencies.iter().map(move |f| f[n]);
    (1..count)
        .filter_map(|n| {
            let from = of(n - 1).fold(0.0, f64::max);
            let to = of(n).fold(f64::INFINITY, f64::min);
            (to > (1.0 + NARROW) * from).then_some(Stop { above: n, from, to })
        })
        .collect()
}

/// The lowest curves of the cell between `corner` and `corner + sides` that
/// `tape` fills.
pub fn waves(
    tape: &Tape,
    (corner, sides): (DVec3, DVec3),
    of: &Waving,
    look: &Look,
    told: &dyn Fn(f64),
    stopped: &(dyn Fn() -> bool + Sync),
) -> Result<Bands, WavingError> {
    let cubes = cut(tape, corner, sides, look.voxels, stopped);
    let (frame, own) = cubes.map_err(WavingError::Cell)?;
    let cubes = Cubes::new(frame.dims, look.scale * frame.cell, &own, of);
    along(&cubes, of, look, told, stopped)
}

fn along(
    cubes: &Cubes,
    of: &Waving,
    look: &Look,
    told: &dyn Fn(f64),
    stopped: &dyn Fn() -> bool,
) -> Result<Bands, WavingError> {
    let longest = cubes.dims.into_iter().max().unwrap_or(1) as f64 * cubes.side;
    let shift = (cubes.speed(of) / longest).powi(2);
    let (path, steps) = (look.path, look.steps.max(1));
    let legs = path.len().saturating_sub(1);
    if legs == 0 {
        return Err(SolveError::Shape.into());
    }
    let mut order = None;
    let mut out = Bands {
        at: Vec::new(),
        frequencies: Vec::new(),
        stops: Vec::new(),
        voxels: cubes.dims.into_iter().min().unwrap_or(0),
    };
    for n in 0..=legs * steps {
        if stopped() {
            return Err(SolveError::Stopped.into());
        }
        let leg = (n / steps).min(legs - 1);
        let part = (n - leg * steps) as f64 / steps as f64;
        let phase = [0, 1, 2].map(|i| {
            let (a, b) = (path[leg][i], path[leg + 1][i]);
            a + part * (b - a)
        });
        out.at.push(leg as f64 + part);
        let own = lowest(cubes, &mut order, phase, look.count, shift, stopped)?;
        out.frequencies.push(own);
        told((n + 1) as f64 / (legs * steps + 1) as f64);
    }
    out.stops = stops(&out.frequencies);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_topology::elastic::stiffness::isotropic;

    fn never() -> bool {
        false
    }

    /// Steel and plastic, 50 mm each, one after the other along z, without
    /// contraction so that a layer waves as a rod does. Closed:
    /// `cos kL = cos a cos b - (z1/z2 + z2/z1) / 2 sin a sin b`.
    fn closed(hertz: f64, softer: f64) -> f64 {
        let of = |young: f64, density: f64| {
            let speed = (softer * young / density).sqrt();
            (softer * young / speed, TAU * hertz * 50.0 / speed)
        };
        let ((z1, a), (z2, b)) = (of(210_000.0, 7.85e-9), of(3000.0, 1.2e-9));
        a.cos() * b.cos() - 0.5 * (z1 / z2 + z2 / z1) * a.sin() * b.sin()
    }

    fn rod() -> (Cubes, Waving) {
        let of = Waving {
            solid: (isotropic(210_000.0, 0.0), 7.85e-9),
            filler: Some((isotropic(3000.0, 0.0), 1.2e-9)),
        };
        let own: Vec<f32> = (0..2 * 2 * 20)
            .map(|e| f32::from(u8::from(e / 4 < 10)))
            .collect();
        (Cubes::new([2, 2, 20], 5.0, &own, &of), of)
    }

    #[test]
    fn waves_in_layers_have_their_closed_form() {
        let (cubes, of) = rod();
        for phase in [0.5, 2.0, PI] {
            let shift = (cubes.speed(&of) / 100.0).powi(2);
            let all = lowest(&cubes, &mut None, [0.0, 0.0, phase], 3, shift, &never).unwrap();
            // Two that shake across, then one along: a shear stiffness of E/2.
            let want = phase.cos();
            assert!((closed(all[0], 0.5) - want).abs() < 0.01, "{all:?}");
            assert!((all[1] / all[0] - 1.0).abs() < 1e-6);
            assert!((closed(all[2], 1.0) - want).abs() < 0.01, "{all:?}");
        }
    }

    /// Along the rod nothing passes from 3829.80 Hz, where the first wave
    /// along it ends.
    #[test]
    fn some_frequencies_do_not_pass() {
        let (cubes, of) = rod();
        let path = [[0.0; 3], [0.0, 0.0, PI]];
        let look = Look {
            voxels: 2,
            scale: 1.0,
            path: &path,
            steps: 4,
            count: 5,
        };
        let own = along(&cubes, &of, &look, &|_| (), &never).unwrap();
        assert_eq!(own.frequencies.len(), 5);
        assert!(own.frequencies[0][2] < 1.0, "it moves as a whole");
        let first = own.stops.iter().find(|s| s.above == 3).unwrap();
        assert!((first.from / 3829.80 - 1.0).abs() < 0.002, "{first:?}");
        // The next ones shake across: 11 010 Hz, on these cubes 0.4 % more.
        assert!(first.to > 10_900.0 && first.to < 11_200.0, "{first:?}");
    }
}
