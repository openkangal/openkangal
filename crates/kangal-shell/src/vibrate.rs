// SPDX-License-Identifier: AGPL-3.0-or-later
//! Free vibration of a held model.

use crate::matrices;
use crate::model::{Model, ShellError};
use crate::rest::Held;
use crate::system::Assembly;
use glam::DVec3;
use kangal_linsolve::{largest_pairs, orthonormal, Csr, Pair, Pencil, SolveError};
use std::f64::consts::TAU;

#[derive(Clone, Debug)]
pub struct Mode {
    /// Per second, when mass, length and time fit together (t, mm, s with N).
    pub frequency: f64,
    /// All unknowns of the model, for a modal mass of 1: six for each point,
    /// then three for each node of the solids.
    pub shape: Vec<f64>,
    /// The part of the whole mass that moves along each axis.
    pub share: DVec3,
    /// What is left of the equations over their size.
    pub remainder: f64,
}

#[derive(Clone, Debug)]
pub struct Vibrations {
    pub mass: f64,
    /// By rising frequency.
    pub modes: Vec<Mode>,
}

struct Swinging<'a> {
    held: &'a Held,
    mass: &'a Csr,
}

impl Pencil for Swinging<'_> {
    fn size(&self) -> usize {
        self.held.unknowns.free
    }

    fn solve(&self, b: &[f64]) -> Result<Vec<f64>, SolveError> {
        self.held.factor.solve(b)
    }

    fn solve_all(&self, b: &[Vec<f64>]) -> Result<Vec<Vec<f64>>, SolveError> {
        self.held.factor.solve_all(b)
    }

    fn mass(&self, x: &[f64], y: &mut [f64]) {
        self.mass.matvec(x, y);
    }
}

/// The pairs turned once more through the equations, each then freed of those
/// before it. The search ends when the shapes are settled; the forces that make
/// the walls stretch are still off by many times as much, because the walls are
/// so much stiffer than their bending. This turn takes that out.
fn settled(p: &Swinging, pairs: Vec<Pair>) -> Result<Vec<Pair>, SolveError> {
    let weighed = |v: &[f64]| {
        let mut b = vec![0.0; v.len()];
        p.mass(v, &mut b);
        b
    };
    let sides: Vec<_> = pairs.iter().map(|pair| weighed(&pair.vector)).collect();
    let vectors = orthonormal(p, p.solve_all(&sides)?);
    if vectors.len() < pairs.len() {
        return Ok(pairs);
    }
    Ok(vectors
        .into_iter()
        .map(|vector| {
            // Length 1 in the mass: the strain energy is `1 / theta`.
            let mut pulled = vec![0.0; vector.len()];
            p.held.matrix.matvec(&vector, &mut pulled);
            let energy: f64 = pulled.iter().zip(&vector).map(|(a, b)| a * b).sum();
            Pair {
                theta: 1.0 / energy,
                vector,
            }
        })
        .collect())
}

/// `|a - b| / |a|`.
pub(crate) fn off(a: &[f64], b: &[f64]) -> f64 {
    let own: f64 = a.iter().map(|a| a * a).sum();
    let gap: f64 = a.iter().zip(b).map(|(a, b)| (a - b).powi(2)).sum();
    (gap / own).sqrt()
}

impl Model {
    /// The lowest `count` modes. Values that are prescribed count as held.
    pub fn vibrate(
        &self,
        count: usize,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Vibrations, ShellError> {
        let held = Held::new(self, stopped)?;
        let u = &held.unknowns;
        let mut assembly = Assembly::new(u);
        // The mass of the whole along one axis.
        let mut whole = 0.0;
        matrices::mass(self, u, &held.layers, stopped, &mut |places, m| {
            assembly.add(places, m);
            let along = |n: &usize| u.is_displacement(*n) && u.axis(*n) == 0;
            for (r, row) in places.iter().zip(m.chunks_exact(places.len())) {
                if along(r) {
                    let own = places.iter().zip(row).filter(|(c, _)| along(c));
                    whole += own.map(|(_, m)| m).sum::<f64>();
                }
            }
        })?;
        let mass = assembly.finish();
        let pencil = Swinging {
            held: &held,
            mass: &mass,
        };
        let pairs = settled(&pencil, largest_pairs(&pencil, &[], count, stopped)?)?;
        // A rigid motion along each axis, as far as the supports let it.
        let rigid = DVec3::AXES.map(|axis| {
            let all: Vec<f64> = (0..u.count())
                .map(|n| f64::from(u8::from(u.is_displacement(n))) * axis[u.axis(n)])
                .collect();
            all
        });
        let mut pushed = [const { Vec::new() }; 3];
        for (pushed, rigid) in pushed.iter_mut().zip(&rigid) {
            let mut f = vec![0.0; u.count()];
            matrices::mass(self, u, &held.layers, stopped, &mut |p, m| {
                for (r, row) in p.iter().zip(m.chunks_exact(p.len())) {
                    f[*r] += row.iter().zip(p).map(|(m, c)| m * rigid[*c]).sum::<f64>();
                }
            })?;
            *pushed = u.gather(&f);
        }
        let modes = pairs
            .into_iter()
            .map(|pair| {
                let (mut a, mut m) = (vec![0.0; u.free], vec![0.0; u.free]);
                held.matrix.matvec(&pair.vector, &mut a);
                mass.matvec(&pair.vector, &mut m);
                m.iter_mut().for_each(|m| *m /= pair.theta);
                let share = pushed.each_ref().map(|f| {
                    let own: f64 = f.iter().zip(&pair.vector).map(|(f, v)| f * v).sum();
                    own * own / whole
                });
                Mode {
                    frequency: pair.theta.powf(-0.5) / TAU,
                    shape: u.spread(&pair.vector, false),
                    share: DVec3::from_array(share),
                    remainder: off(&a, &m),
                }
            })
            .collect();
        Ok(Vibrations { mass: whole, modes })
    }
}
