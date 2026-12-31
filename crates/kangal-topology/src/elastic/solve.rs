// SPDX-License-Identifier: AGPL-3.0-or-later
//! The displacements of a body on a grid: conjugate gradients in `f64`,
//! preconditioned by a cycle over the coarser grids in `f32`.
//!
//! `kangal-linsolve` has the same iteration for matrices that are held; this
//! one starts from an earlier solution and spreads its sums over threads.

use super::coarse::Fine;
use super::cubes::Cubes;
use super::model::{Force, Model};
use super::multigrid::Multigrid;
use super::stiffness::{cube_stiffness, Matrix24, Matrix6};
use super::ElasticError;
use glam::DVec3;
use kangal_voxel::{threads, Frame};

/// When a solution is good enough.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tolerance {
    /// The unbalanced part of the load that may be left.
    pub residual: f64,
    pub iterations: usize,
}

impl Default for Tolerance {
    fn default() -> Tolerance {
        Tolerance {
            residual: 1e-6,
            iterations: 1500,
        }
    }
}

/// The displacements of every node.
#[derive(Clone, Debug, PartialEq)]
pub struct Displacements {
    pub(crate) values: Vec<f64>,
    /// What the load does on its way: `Σ force · displacement`, N mm.
    pub compliance: f64,
    pub iterations: usize,
    pub residual: f64,
}

/// A body on a grid with its supports.
pub struct Solver {
    frame: Frame,
    material: Vec<Matrix6>,
    stiffness: Vec<Matrix24>,
    free: Vec<f32>,
    touched: Vec<bool>,
}

impl Displacements {
    /// The largest way of any node along an axis, mm.
    pub(crate) fn largest(&self) -> f64 {
        self.values.iter().fold(0.0, |m, v| m.max(v.abs()))
    }

    /// All of it so many times.
    pub(crate) fn times(mut self, part: f64) -> Displacements {
        self.values.iter_mut().for_each(|v| *v *= part);
        self
    }
}

impl Solver {
    /// `materials`: one, or several that a voxel holds shares of.
    pub fn new(model: &Model, materials: &[Matrix6]) -> Result<Solver, ElasticError> {
        let sound = |d: &Matrix6| {
            d.iter().flatten().all(|v| v.is_finite()) && (0..6).all(|r| d[r][r] >= 0.0)
        };
        if materials.is_empty() || !materials.iter().all(sound) {
            return Err(ElasticError::Material);
        }
        let free = model.free()?;
        let lattice = model.lattice();
        let touched = (0..lattice.cube_count())
            .map(|e| {
                let at = model.frame.cube(e);
                (0..24).any(|r| {
                    let node = super::grid::Lattice::corner(at, r / 3);
                    free[lattice.place(node, r % 3)] == 0.0
                })
            })
            .collect();
        let cell = model.frame.cell;
        let scaled = |d: &Matrix6| cube_stiffness(d).map(|row| row.map(|v| v * cell));
        Ok(Solver {
            frame: model.frame,
            material: materials.to_vec(),
            stiffness: materials.iter().map(scaled).collect(),
            free,
            touched,
        })
    }

    pub fn frame(&self) -> &Frame {
        &self.frame
    }

    pub fn materials(&self) -> &[Matrix6] {
        &self.material
    }

    /// The stiffness of a voxel wholly of material `m`.
    pub(crate) fn stiffness_of(&self, m: usize) -> &Matrix24 {
        &self.stiffness[m]
    }

    fn lattice(&self) -> super::grid::Lattice {
        super::grid::Lattice {
            cubes: self.frame.dims,
        }
    }

    /// Gets ready to solve for given stiffnesses. `share[m][e]` is how much
    /// of material `m` voxel `e` has, 0 to 1; a voxel with none is empty.
    pub fn prepare<'a>(
        &'a self,
        share: &'a [Vec<f32>],
        stopped: &dyn Fn() -> bool,
    ) -> Result<Prepared<'a>, ElasticError> {
        assert_eq!(
            share.len(),
            self.stiffness.len(),
            "a share of each material"
        );
        let lattice = self.lattice();
        let fine = Fine {
            lattice,
            stiffness: &self.stiffness,
            share,
            free: &self.free,
            touched: &self.touched,
        };
        let cubes = Cubes::<f32>::new(lattice, &self.stiffness, share);
        let mut diagonal = cubes.diagonal(&self.stiffness);
        for (d, free) in diagonal.iter_mut().zip(&self.free) {
            *d *= free;
        }
        Ok(Prepared {
            solver: self,
            cubes: Cubes::new(lattice, &self.stiffness, share),
            cycle: Multigrid::new(&fine, cubes, diagonal.clone(), stopped)?,
            diagonal,
        })
    }

    /// The displacements under each of `forces`, one after the other.
    pub fn solve(
        &self,
        share: &[Vec<f32>],
        forces: &[Force],
        tolerance: Tolerance,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Vec<Displacements>, ElasticError> {
        let mut ready = self.prepare(share, stopped)?;
        forces
            .iter()
            .map(|f| ready.solve(f, None, tolerance, stopped))
            .collect()
    }

    /// The forces in the order of the displacements, without what the
    /// supports take at once.
    fn load(&self, force: &Force, diagonal: &[f32]) -> Result<Vec<f64>, ElasticError> {
        let lattice = self.lattice();
        let mut out = vec![0.0; lattice.size()];
        for (node, f) in &force.on {
            for (c, f) in f.to_array().into_iter().enumerate() {
                let place = lattice.place_of(*node, c);
                if f == 0.0 || self.free[place] == 0.0 {
                    continue;
                }
                if diagonal[place] == 0.0 {
                    return Err(ElasticError::ForceInEmpty);
                }
                out[place] += f;
            }
        }
        if out.iter().all(|f| *f == 0.0) {
            return Err(ElasticError::NoForce);
        }
        Ok(out)
    }

    /// The energy `u · K u` of every voxel if it were wholly of material
    /// `m`, N mm.
    pub fn energies(&self, u: &Displacements, m: usize) -> Vec<f32> {
        self.mutual_energies(u, u, m)
    }

    /// `u · K v` of every voxel if it were wholly of material `m`.
    pub fn mutual_energies(&self, u: &Displacements, v: &Displacements, m: usize) -> Vec<f32> {
        let cubes = Cubes::<f64>::new(self.lattice(), &self.stiffness[m..=m], &[]);
        cubes.energies(&u.values, &v.values, 0)
    }

    /// The displacement of a node.
    pub fn at_node(&self, u: &Displacements, node: usize) -> DVec3 {
        let lattice = self.lattice();
        DVec3::from_array([0, 1, 2].map(|c| u.values[lattice.place_of(node, c)]))
    }

    /// The displacements of the corners of voxel `e`.
    pub(crate) fn corners(&self, u: &Displacements, e: usize) -> [f64; 24] {
        let lattice = self.lattice();
        let at = self.frame.cube(e);
        std::array::from_fn(|r| {
            u.values[lattice.place(super::grid::Lattice::corner(at, r / 3), r % 3)]
        })
    }
}

/// A body with given stiffnesses, to be solved for several loads.
pub struct Prepared<'a> {
    solver: &'a Solver,
    cubes: Cubes<'a, f64>,
    pub(super) cycle: Multigrid<'a>,
    diagonal: Vec<f32>,
}

impl Prepared<'_> {
    /// Which displacements are free and have some stiffness.
    pub(super) fn moving_places(&self) -> Vec<bool> {
        let all = self.diagonal.iter().zip(&self.solver.free);
        all.map(|(d, f)| *d > 0.0 && *f != 0.0).collect()
    }

    /// The stiffness of the free displacements times `v`.
    pub(super) fn stiffly(&self, v: &[f64], out: &mut [f64]) {
        self.cubes.apply(v, out);
        freed(out, &self.solver.free);
    }

    /// The displacements under `force`; `start`: some that are near.
    pub fn solve(
        &mut self,
        force: &Force,
        start: Option<&Displacements>,
        tolerance: Tolerance,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Displacements, ElasticError> {
        let load = self.solver.load(force, &self.diagonal)?;
        let whole = dot(&load, &load).sqrt();
        let mut own = Iteration {
            cubes: &self.cubes,
            free: &self.solver.free,
            cycle: &mut self.cycle,
            whole,
        };
        own.run(&load, start, tolerance, stopped)
    }
}

impl Prepared<'_> {
    /// The sum of the forces the supports give back, N.
    pub fn reaction(&self, u: &Displacements, force: &Force) -> DVec3 {
        let mut y = vec![0.0; u.values.len()];
        self.cubes.apply(&u.values, &mut y);
        let lattice = self.solver.lattice();
        // What the load leaves on held nodes the support takes at once.
        for (node, f) in &force.on {
            for (c, f) in f.to_array().into_iter().enumerate() {
                y[lattice.place_of(*node, c)] -= f;
            }
        }
        let held = |c: usize| -> f64 {
            (0..lattice.node_count())
                .map(|n| lattice.place_of(n, c))
                .filter(|p| self.solver.free[*p] == 0.0)
                .map(|p| y[p])
                .sum()
        };
        DVec3::new(held(0), held(1), held(2))
    }
}

/// Values handed to a thread at once.
const PIECE: usize = 1 << 15;

pub(super) fn dot(a: &[f64], b: &[f64]) -> f64 {
    threads::sum(a.len(), |r| {
        a[r.clone()].iter().zip(&b[r]).map(|(a, b)| a * b).sum()
    })
}

/// `out += w · from`.
pub(super) fn add(out: &mut [f64], w: f64, from: &[f64]) {
    threads::light(out, PIECE, |n, piece| {
        for (o, v) in piece.iter_mut().zip(&from[n * PIECE..]) {
            *o += w * v;
        }
    });
}

/// Takes the held displacements out.
fn freed(y: &mut [f64], free: &[f32]) {
    threads::light(y, PIECE, |n, piece| {
        for (y, f) in piece.iter_mut().zip(&free[n * PIECE..]) {
            *y *= f64::from(*f);
        }
    });
}

/// Rounds without progress after which the iteration has done what rounding
/// lets it.
const PATIENCE: usize = 60;

struct Iteration<'i, 'a> {
    cubes: &'i Cubes<'a, f64>,
    free: &'i [f32],
    cycle: &'i mut Multigrid<'a>,
    /// The size of the load.
    whole: f64,
}

impl Iteration<'_, '_> {
    /// The stiffness of the free displacements.
    fn apply(&self, x: &[f64], y: &mut [f64]) {
        self.cubes.apply(x, y);
        freed(y, self.free);
    }

    fn run(
        &mut self,
        load: &[f64],
        start: Option<&Displacements>,
        tolerance: Tolerance,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Displacements, ElasticError> {
        let n = load.len();
        let mut x = start.map_or_else(|| vec![0.0; n], |s| s.values.clone());
        let mut r = load.to_vec();
        let mut product = vec![0.0; n];
        if start.is_some() {
            self.apply(&x, &mut product);
            add(&mut r, -1.0, &product);
        }
        let mut z = vec![0.0; n];
        let mut p = vec![0.0; n];
        let mut rz = 1.0;
        let mut left = dot(&r, &r).sqrt() / self.whole;
        let (mut best, mut best_at) = (left, 0);
        let mut iterations = 0;
        // Goes on for what is not a number too: the next round refuses it.
        while !(left <= tolerance.residual) {
            if stopped() {
                return Err(ElasticError::Stopped);
            }
            if iterations >= tolerance.iterations || iterations - best_at > PATIENCE {
                return Err(ElasticError::NoConvergence(left));
            }
            iterations += 1;
            self.cycle.cycle(&r, &mut z)?;
            let next = dot(&r, &z);
            let keep = if iterations == 1 { 0.0 } else { next / rz };
            rz = next;
            threads::light(&mut p, PIECE, |n, piece| {
                for (p, z) in piece.iter_mut().zip(&z[n * PIECE..]) {
                    *p = z + keep * *p;
                }
            });
            self.apply(&p, &mut product);
            let bend = dot(&p, &product);
            // Not a number ends here too.
            if !(bend > 0.0 && rz > 0.0) {
                return Err(ElasticError::NotHeld);
            }
            let way = rz / bend;
            add(&mut x, way, &p);
            add(&mut r, -way, &product);
            left = dot(&r, &r).sqrt() / self.whole;
            if left < 0.9 * best {
                (best, best_at) = (left, iterations);
            }
        }
        Ok(Displacements {
            compliance: dot(load, &x),
            values: x,
            iterations,
            residual: left,
        })
    }
}
