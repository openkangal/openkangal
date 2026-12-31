// SPDX-License-Identifier: AGPL-3.0-or-later
//! Free vibration of a held structure under stress and while it turns, seen
//! from the turning structure:
//!
//! `M u'' + 2 w C u' + (K + Kg - w² Mr) u = 0`
//!
//! with the stiffness `Kg` of the stress, the mass `Mr` in the directions
//! across the axis (a mass that moves out is pulled further out: the
//! **softening**) and the Coriolis matrix `C`. The modes are those without
//! `C`; [`super::Coriolis`] says how it splits them.

use super::assembled::Assembled;
use super::buckling::{not_positive, over};
use super::parts::{Added, PerPair, Softening, EVEN};
use super::{Coriolis, LoadedError, Subject};
use crate::conditions::Axis;
use crate::coupling::masses::straight;
use crate::geometric::Prestress;
use crate::modal::participation;
use crate::system::SolveOptions;
use kangal_linsolve::{largest_pairs, Block, Pencil, SolveError};

/// The structure turns about an axis, right-handed.
#[derive(Clone, Copy, Debug)]
pub struct Turning {
    pub axis: Axis,
    /// rad/s.
    pub speed: f64,
}

/// What is asked for.
#[derive(Clone, Copy, Debug)]
pub struct LoadedRequest<'a> {
    /// Of each body, in the mass unit that goes with force and length.
    pub densities: &'a [f64],
    /// How many modes, the lowest ones.
    pub count: usize,
    /// The state of each body, of a linear static solution. For a structure
    /// that turns it must hold the pull of the turning.
    pub stress: Option<&'a [Prestress]>,
    /// Its softening counts here, in place of [`Prestress::pull`], and its
    /// forces of Coriolis besides.
    pub turning: Option<Turning>,
}

#[derive(Clone, Debug)]
pub struct LoadedMode {
    /// The square of the angular frequency.
    pub omega2: f64,
    /// Three values per node, body after body, for a modal mass of 1.
    pub shape: Vec<f64>,
    /// The part of the mass that moves along x, y and z.
    pub participation: [f64; 3],
    /// What is left of the equations over their parts.
    pub remainder: f64,
}

#[derive(Clone, Debug)]
pub struct LoadedModes {
    pub mass: f64,
    /// By rising frequency.
    pub modes: Vec<LoadedMode>,
    /// Of a structure that turns.
    pub coriolis: Option<Coriolis>,
}

pub(super) struct Vibrating<'a> {
    pub assembled: &'a Assembled,
    pub mass: &'a PerPair,
    pub stopped: &'a dyn Fn() -> bool,
}

impl Pencil for Vibrating<'_> {
    fn size(&self) -> usize {
        self.assembled.size()
    }

    fn solve(&self, b: &[f64]) -> Result<Vec<f64>, SolveError> {
        Ok(self.solve_all(&[b.to_vec()])?.swap_remove(0))
    }

    fn solve_all(&self, b: &[Vec<f64>]) -> Result<Vec<Vec<f64>>, SolveError> {
        self.assembled.solve_all(b, self.stopped)
    }

    fn mass(&self, x: &[f64], y: &mut [f64]) {
        let u = self.assembled.expand(x);
        let mut f = vec![0.0; u.len()];
        self.mass.apply(&u, &mut f);
        y.copy_from_slice(&self.assembled.gather(&f));
    }
}

/// `-w² (1 - a aᵀ)`.
fn softening(turning: &Turning) -> Block {
    let (a, w2) = (turning.axis.direction, turning.speed * turning.speed);
    std::array::from_fn(|k| w2 * (a[k / 3] * a[k % 3] - EVEN[k]))
}

/// The lowest modes of `subject`, which must be held.
pub fn loaded_modes(
    subject: Subject,
    request: &LoadedRequest,
    options: &SolveOptions,
) -> Result<LoadedModes, LoadedError> {
    subject.check()?;
    if request.count == 0 {
        return Err(LoadedError::BadInput("the number of modes"));
    }
    if request.turning.is_some_and(|t| !t.speed.is_finite()) {
        return Err(LoadedError::BadInput("the speed of turning"));
    }
    let (meshes, laws) = (subject.meshes(), subject.laws()?);
    let mass = PerPair::mass_of(&subject, request.densities, options.stopped)?;
    if request.turning.is_some() && mass.has_more() {
        return Err(LoadedError::BadInput(
            "a point mass, or one spread over faces, on a part that turns",
        ));
    }
    let stress = (request.stress)
        .map(|s| PerPair::stress(&meshes, &laws, s, options.stopped))
        .transpose()?;
    let mut added = Added::default();
    if let Some(stress) = &stress {
        added.push(stress, EVEN);
    }
    let softening = match (&request.turning, request.stress) {
        (Some(turning), _) => Softening::Even(softening(turning)),
        (None, Some(s)) => Softening::of(&subject, request.densities, s, options.stopped)?,
        (None, None) => Softening::None,
    };
    added.soften(&softening, Some(&mass));
    let has_state = stress.is_some() || request.turning.is_some();
    let assembled =
        Assembled::new(&subject, &added, options).map_err(|e| not_positive(e, has_state))?;
    let nodes = meshes.iter().map(|m| m.nodes.len()).sum();
    let vibrating = Vibrating {
        assembled: &assembled,
        mass: &mass,
        stopped: options.stopped,
    };
    let modes = modes_of(&vibrating, &[], 0.0, request.count, nodes)?;
    let modes: Vec<LoadedMode> = modes.into_iter().map(|m| m.1).collect();
    let coriolis = (request.turning).map(|t| Coriolis::new(&t, &modes, &mass));
    Ok(LoadedModes {
        mass: mass.total(),
        modes,
        coriolis,
    })
}

/// The lowest modes by rising frequency, each with its unknowns; the shapes
/// have the values of the first `nodes` nodes. `known`: modes found otherwise,
/// which are left out; `shift`: the part of the mass that is in the stiffness
/// besides.
pub(super) fn modes_of(
    vibrating: &Vibrating,
    known: &[Vec<f64>],
    shift: f64,
    count: usize,
    nodes: usize,
) -> Result<Vec<(Vec<f64>, LoadedMode)>, LoadedError> {
    let (assembled, mass) = (vibrating.assembled, vibrating.mass);
    let total = mass.total();
    let mut out = Vec::with_capacity(count);
    for pair in largest_pairs(vibrating, known, count, vibrating.stopped)? {
        let shifted = 1.0 / pair.theta;
        let (mut k, mut m) = (vec![0.0; pair.vector.len()], vec![0.0; pair.vector.len()]);
        assembled.apply(&pair.vector, &mut k);
        vibrating.mass(&pair.vector, &mut m);
        m.iter_mut().for_each(|m| *m *= shifted);
        let mut shape = assembled.expand(&pair.vector);
        let mut momentum = vec![0.0; shape.len()];
        mass.apply(&shape, &mut momentum);
        shape.truncate(3 * nodes);
        let mode = LoadedMode {
            omega2: shifted - shift,
            shape,
            participation: participation(&straight(&momentum, nodes), total),
            remainder: over(&k, &m),
        };
        out.push((pair.vector, mode));
    }
    out.sort_by(|a, b| a.1.omega2.total_cmp(&b.1.omega2));
    Ok(out)
}
