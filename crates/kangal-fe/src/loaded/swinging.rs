// SPDX-License-Identifier: AGPL-3.0-or-later
//! The equations of a held structure that swings, for others that swing with
//! it: a fluid it holds (`docs/design/sound.md`, "Together with what it
//! holds").

use super::assembled::Assembled;
use super::buckling::not_positive;
use super::parts::{Added, PerPair, Softening, EVEN};
use super::{LoadedError, Prestress, Subject};
use crate::system::SolveOptions;
use kangal_linsolve::SolveError;

/// Stiffness and mass of a structure over its unknowns: what is left of its
/// freedoms when those that are held or follow others are taken out.
pub struct Swinging<'a> {
    assembled: Assembled,
    mass: PerPair,
    /// Of all bodies.
    nodes: usize,
    stopped: &'a dyn Fn() -> bool,
}

impl<'a> Swinging<'a> {
    /// `subject` must be held; `densities` and `stress` as in
    /// [`super::LoadedRequest`].
    pub fn new(
        subject: Subject,
        densities: &[f64],
        stress: Option<&[Prestress]>,
        options: &SolveOptions<'a>,
    ) -> Result<Swinging<'a>, LoadedError> {
        subject.check()?;
        let (meshes, laws) = (subject.meshes(), subject.laws()?);
        let mass = PerPair::mass_of(&subject, densities, options.stopped)?;
        let softening = match stress {
            Some(s) => Softening::of(&subject, densities, s, options.stopped)?,
            None => Softening::None,
        };
        let stress = stress
            .map(|s| PerPair::stress(&meshes, &laws, s, options.stopped))
            .transpose()?;
        let mut added = Added::default();
        if let Some(stress) = &stress {
            added.push(stress, EVEN);
        }
        added.soften(&softening, Some(&mass));
        let assembled = Assembled::new(&subject, &added, options)
            .map_err(|e| not_positive(e, stress.is_some()))?;
        Ok(Swinging {
            assembled,
            mass,
            nodes: meshes.iter().map(|m| m.nodes.len()).sum(),
            stopped: options.stopped,
        })
    }

    /// The number of unknowns.
    pub fn size(&self) -> usize {
        self.assembled.size()
    }

    /// The displacements of the nodes, three for each, body after body.
    pub fn expand(&self, x: &[f64]) -> Vec<f64> {
        let mut u = self.assembled.expand(x);
        u.truncate(3 * self.nodes);
        u
    }

    /// Forces on the nodes as forces on the unknowns.
    pub fn gather(&self, forces: &[f64]) -> Vec<f64> {
        let zero = vec![0.0; self.size()];
        // Points of joints come after the nodes; nothing pushes them.
        let mut all = vec![0.0; self.assembled.expand(&zero).len()];
        all[..forces.len()].copy_from_slice(forces);
        self.assembled.gather(&all)
    }

    /// `y = K x`.
    pub fn stiffness(&self, x: &[f64], y: &mut [f64]) {
        self.assembled.apply(x, y);
    }

    /// `y = M x`.
    pub fn mass(&self, x: &[f64], y: &mut [f64]) {
        let u = self.assembled.expand(x);
        let mut f = vec![0.0; u.len()];
        self.mass.apply(&u, &mut f);
        y.copy_from_slice(&self.assembled.gather(&f));
    }

    /// `K⁻¹ b`.
    pub fn solve_all(&self, b: &[Vec<f64>]) -> Result<Vec<Vec<f64>>, SolveError> {
        self.assembled.solve_all(b, self.stopped)
    }

    /// The mass of all bodies.
    pub fn total(&self) -> f64 {
        self.mass.total()
    }
}
