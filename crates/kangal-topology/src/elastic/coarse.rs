// SPDX-License-Identifier: AGPL-3.0-or-later
//! The stiffness of the cubes of coarse grids: `Pᵀ K P` over the fine cubes
//! in each, with the held displacements taken out first. That keeps the
//! coarse grids true where stiff and soft cubes mix (Amir, Aage and
//! Lazarov, "On multigrid-CG for efficient topology optimization", 2014).

use super::grid::Lattice;
use super::stiffness::{high, Matrix24};
use super::transfer::Step;
use kangal_voxel::threads;

/// The part of coarse corner `a` in the displacement of fine corner `b`.
type Weights = [[f64; 8]; 8];

/// The weights of the fine cube `child` inside a coarse one of `factor`
/// cubes along each axis.
fn weights(child: [usize; 3], factor: [usize; 3]) -> Weights {
    let mut w = [[0.0; 8]; 8];
    for (b, row) in w.iter_mut().enumerate() {
        for (a, w) in row.iter_mut().enumerate() {
            *w = (0..3)
                .map(|x| {
                    let t = (child[x] as f64 + f64::from(u8::from(high(b, x)))) / factor[x] as f64;
                    if high(a, x) {
                        t
                    } else {
                        1.0 - t
                    }
                })
                .product();
        }
    }
    w
}

/// `Pᵀ K P`.
fn coarsened(k: &Matrix24, w: &Weights) -> Matrix24 {
    let mut half = [[0.0; 24]; 24];
    for (row, out) in k.iter().zip(&mut half) {
        for (b, w) in w.iter().enumerate() {
            for (a, w) in w.iter().enumerate() {
                if *w != 0.0 {
                    for d in 0..3 {
                        out[3 * a + d] += row[3 * b + d] * w;
                    }
                }
            }
        }
    }
    let mut out = [[0.0; 24]; 24];
    for (b, w) in w.iter().enumerate() {
        for (a, w) in w.iter().enumerate() {
            if *w != 0.0 {
                for c in 0..3 {
                    add(&mut out[3 * a + c], &half[3 * b + c], *w);
                }
            }
        }
    }
    out
}

fn add(to: &mut [f64; 24], from: &[f64; 24], w: f64) {
    for (o, v) in to.iter_mut().zip(from) {
        *o += w * v;
    }
}

/// The cubes inside a coarse one, x first.
fn children(factor: [usize; 3]) -> impl Iterator<Item = [usize; 3]> {
    let [fx, fy, fz] = factor;
    (0..fx * fy * fz).map(move |n| [n % fx, n / fx % fy, n / (fx * fy)])
}

/// What a model gives to all its grids.
pub(crate) struct Fine<'a> {
    pub lattice: Lattice,
    pub stiffness: &'a [Matrix24],
    pub share: &'a [Vec<f32>],
    /// 1 for displacements that are free, 0 for held ones.
    pub free: &'a [f32],
    /// Cubes with a held displacement.
    pub touched: &'a [bool],
}

/// The stiffness of coarse cubes straight from the finest grid.
pub(crate) struct FromFine<'a> {
    fine: &'a Fine<'a>,
    factor: [usize; 3],
    weights: Vec<Weights>,
    /// For each material and child.
    made: Vec<Vec<Matrix24>>,
}

impl<'a> FromFine<'a> {
    /// `factor`: fine cubes in a coarse one along each axis.
    pub fn new(fine: &'a Fine<'a>, factor: [usize; 3]) -> FromFine<'a> {
        let weights: Vec<Weights> = children(factor).map(|c| weights(c, factor)).collect();
        let made = fine
            .stiffness
            .iter()
            .map(|k| weights.iter().map(|w| coarsened(k, w)).collect())
            .collect();
        FromFine {
            fine,
            factor,
            weights,
            made,
        }
    }

    pub fn matrix(&self, at: [usize; 3]) -> Option<Matrix24> {
        let cubes = self.fine.lattice.cubes;
        let mut out = [[0.0; 24]; 24];
        let mut any = false;
        for (n, child) in children(self.factor).enumerate() {
            let own = [0, 1, 2].map(|a| at[a] * self.factor[a] + child[a]);
            if (0..3).any(|a| own[a] >= cubes[a]) {
                continue;
            }
            let e = own[0] + cubes[0] * (own[1] + cubes[1] * own[2]);
            for (m, share) in self.fine.share.iter().enumerate() {
                let s = f64::from(share[e]);
                if s == 0.0 {
                    continue;
                }
                any = true;
                if self.fine.touched[e] {
                    let held = self.with_held(&self.fine.stiffness[m], own);
                    let part = coarsened(&held, &self.weights[n]);
                    for (o, p) in out.iter_mut().zip(&part) {
                        add(o, p, s);
                    }
                } else {
                    for (o, p) in out.iter_mut().zip(&self.made[m][n]) {
                        add(o, p, s);
                    }
                }
            }
        }
        any.then_some(out)
    }

    fn with_held(&self, k: &Matrix24, at: [usize; 3]) -> Matrix24 {
        let free: [f64; 24] = std::array::from_fn(|r| {
            let node = Lattice::corner(at, r / 3);
            f64::from(self.fine.free[self.fine.lattice.place(node, r % 3)])
        });
        std::array::from_fn(|r| std::array::from_fn(|c| free[r] * k[r][c] * free[c]))
    }
}

/// Gives the stiffness of the cubes of a grid.
pub(crate) enum Source<'a> {
    /// Put together from the finest grid each time.
    Fine(FromFine<'a>),
    /// Kept, for grids with few cubes.
    Kept(Kept),
}

impl<'a> Source<'a> {
    /// The finest grid itself.
    pub fn fine(fine: &'a Fine<'a>) -> Source<'a> {
        Source::Fine(FromFine::new(fine, [1; 3]))
    }

    pub fn matrix(&self, at: [usize; 3]) -> Option<Matrix24> {
        match self {
            Source::Fine(f) => f.matrix(at),
            Source::Kept(k) => k.matrix(at),
        }
    }

    /// The next coarser grid.
    pub fn coarser(&self, fine: &'a Fine<'a>, step: &Step) -> Source<'a> {
        match self {
            Source::Fine(own) => {
                let factor = [0, 1, 2].map(|a| own.factor[a] * step.factor[a]);
                let made = FromFine::new(fine, factor);
                // Straight under the finest there are too many to keep.
                if own.factor == [1; 3] {
                    Source::Fine(made)
                } else {
                    Source::Kept(Kept::of(step.coarse, |at| made.matrix(at)))
                }
            }
            Source::Kept(own) => {
                let inside: Vec<_> = children(step.factor)
                    .map(|c| (c, weights(c, step.factor)))
                    .collect();
                Source::Kept(Kept::of(step.coarse, |at| own.coarser(step, &inside, at)))
            }
        }
    }
}

/// The upper triangle of a cube's stiffness.
const TRIANGLE: usize = 300;

/// The stiffness of all cubes of a grid, kept to make the next coarser.
pub(crate) struct Kept {
    lattice: Lattice,
    values: Vec<f32>,
}

impl Kept {
    pub fn of(lattice: Lattice, matrix: impl Fn([usize; 3]) -> Option<Matrix24> + Sync) -> Kept {
        let [nx, ny, _] = lattice.cubes;
        let mut values = vec![0f32; TRIANGLE * lattice.cube_count()];
        threads::pieces(&mut values, TRIANGLE * nx * ny, |k, layer| {
            for (n, own) in layer.chunks_mut(TRIANGLE).enumerate() {
                if let Some(m) = matrix([n % nx, n / nx, k]) {
                    let upper = (0..24).flat_map(|r| (r..24).map(move |c| (r, c)));
                    for (o, (r, c)) in own.iter_mut().zip(upper) {
                        *o = m[r][c] as f32;
                    }
                }
            }
        });
        Kept { lattice, values }
    }

    pub fn matrix(&self, at: [usize; 3]) -> Option<Matrix24> {
        let [nx, ny, _] = self.lattice.cubes;
        let e = at[0] + nx * (at[1] + ny * at[2]);
        let own = &self.values[TRIANGLE * e..][..TRIANGLE];
        if own.iter().all(|v| *v == 0.0) {
            return None;
        }
        let mut out = [[0.0; 24]; 24];
        let upper = (0..24).flat_map(|r| (r..24).map(move |c| (r, c)));
        for (v, (r, c)) in own.iter().zip(upper) {
            out[r][c] = f64::from(*v);
            out[c][r] = out[r][c];
        }
        Some(out)
    }

    /// The stiffness of a cube of the next coarser grid.
    fn coarser(
        &self,
        step: &Step,
        inside: &[([usize; 3], Weights)],
        at: [usize; 3],
    ) -> Option<Matrix24> {
        let mut out = [[0.0; 24]; 24];
        let mut any = false;
        for (child, weights) in inside {
            let own = [0, 1, 2].map(|a| at[a] * step.factor[a] + child[a]);
            if (0..3).any(|a| own[a] >= self.lattice.cubes[a]) {
                continue;
            }
            if let Some(m) = self.matrix(own) {
                any = true;
                let part = coarsened(&m, weights);
                for (o, p) in out.iter_mut().zip(&part) {
                    add(o, p, 1.0);
                }
            }
        }
        any.then_some(out)
    }
}
