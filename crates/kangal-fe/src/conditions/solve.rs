// SPDX-License-Identifier: AGPL-3.0-or-later
//! The linear static solution under any [`Conditions`], and the balance of
//! its forces. Design: `docs/design/fe-conditions.md`.

use super::vector::{add, norm, sub};
use super::{
    free_motions, settle, solids, ConditionError, Conditions, LoadVector, PerElement, Reduction,
    Rests, Resultant,
};
use crate::{element, FeError};
use kangal_field::Mesh;
use kangal_linsolve::{Analysis, Coo, Csr, SolveError};

/// Displacements (mm) and the forces on the part (N), three values per node.
#[derive(Clone, Debug)]
pub struct StaticSolution {
    pub displacement: Vec<f64>,
    /// Of the supports, along the held directions only.
    pub reaction: LoadVector,
    /// Of springs and foundations.
    pub spring: LoadVector,
}

/// The resultants of everything that acts on the part.
#[derive(Clone, Copy, Debug)]
pub struct Balance {
    pub load: Resultant,
    pub reaction: Resultant,
    pub spring: Resultant,
    /// What is left of force and moment as a part of the forces at work;
    /// about 1e-9 for a sound solution.
    pub error: f64,
}

impl StaticSolution {
    /// Sums loads, reactions and springs about `about`.
    pub fn balance(
        &self,
        mesh: &Mesh,
        load: &LoadVector,
        about: [f64; 3],
    ) -> Result<Balance, ConditionError> {
        let vectors = [load, &self.reaction, &self.spring];
        let size = mesh
            .nodes
            .iter()
            .map(|p| norm(sub(*p, about)))
            .fold(0.0, f64::max);
        let mut parts = [Resultant {
            force: [0.0; 3],
            moment: [0.0; 3],
            about,
        }; 3];
        let (mut force, mut moment, mut scale) = ([0.0; 3], [0.0; 3], 0.0);
        for (part, v) in parts.iter_mut().zip(vectors) {
            *part = v.resultant(mesh, about)?;
            force = add(force, part.force);
            moment = add(moment, part.moment);
            scale += v.magnitude();
        }
        let error = if scale > 0.0 && size > 0.0 {
            kangal_field::largest([norm(force) / scale, norm(moment) / (scale * size)])
        } else if scale.is_nan() || size.is_nan() {
            f64::NAN
        } else {
            0.0
        };
        let [load, reaction, spring] = parts;
        Ok(Balance {
            load,
            reaction,
            spring,
            error,
        })
    }
}

/// The stiffness matrix of the mesh for the elastic constants `elastic`
/// (stress for a unit strain, `xx yy zz yz xz xy`), three rows per node.
pub fn assemble_stiffness(
    mesh: &Mesh,
    elastic: PerElement<[[f64; 6]; 6]>,
) -> Result<Csr, ConditionError> {
    let block = solids(mesh)?;
    elastic.check(block.len())?;
    let points = crate::elements::Points::of(mesh);
    let size = 3 * mesh.nodes.len();
    let mut out = Coo::new(size, size);
    for e in 0..block.len() {
        let conn = block.element(e);
        let ke = element::stiffness_in(
            block.ty(e),
            &mesh.nodes,
            conn,
            &elastic.at(e),
            points.alone(e),
        )
        .ok_or(FeError::BadElement(e))?;
        let row_length = 3 * conn.len();
        for (at, v) in ke.into_iter().enumerate() {
            let (r, c) = (at / row_length, at % row_length);
            out.push(
                3 * conn[r / 3] as usize + r % 3,
                3 * conn[c / 3] as usize + c % 3,
                v,
            );
        }
    }
    Ok(out.to_csr())
}

/// Solves the static problem of a mesh; refuses a part that can still move.
pub fn solve_conditions(
    mesh: &Mesh,
    elastic: PerElement<[[f64; 6]; 6]>,
    conditions: &Conditions,
) -> Result<StaticSolution, ConditionError> {
    solve_conditions_with(mesh, elastic, conditions, &Bounds::NONE)
}

/// What a solution may take.
#[derive(Clone, Copy)]
pub struct Bounds<'a> {
    /// The largest factor, in bytes; a larger one is refused
    /// (`SolveError::TooLarge`).
    pub memory: usize,
    /// `true` ends the solution (`SolveError::Stopped`).
    pub stopped: &'a dyn Fn() -> bool,
}

impl Bounds<'_> {
    const NONE: Bounds<'static> = Bounds {
        memory: usize::MAX,
        stopped: &kangal_linsolve::never,
    };
}

/// [`solve_conditions`] within `bounds`.
pub fn solve_conditions_with(
    mesh: &Mesh,
    elastic: PerElement<[[f64; 6]; 6]>,
    conditions: &Conditions,
    bounds: &Bounds,
) -> Result<StaticSolution, ConditionError> {
    let mut springs = conditions.springs.clone();
    conditions.rests.check_nodes(mesh.nodes.len())?;
    springs.add(&conditions.rests.all_pressed());
    match free_motions(mesh, &conditions.supports, &springs)? {
        0 => {}
        n => return Err(ConditionError::FreeMotions(n)),
    }
    solve_bounded(&assemble_stiffness(mesh, elastic)?, conditions, bounds)
}

/// Solves with a stiffness matrix made by the caller, which may hold more
/// than elements (tied faces, stress stiffening). Does not check for free
/// motions.
pub fn solve_system(
    stiffness: &Csr,
    conditions: &Conditions,
) -> Result<StaticSolution, ConditionError> {
    solve_bounded(stiffness, conditions, &Bounds::NONE)
}

/// Solves in rounds where supports can let go, else at once.
fn solve_bounded(
    stiffness: &Csr,
    conditions: &Conditions,
    bounds: &Bounds,
) -> Result<StaticSolution, ConditionError> {
    if conditions.rests.is_empty() {
        return solve_once(stiffness, conditions, bounds);
    }
    conditions.rests.check_nodes(stiffness.nrows / 3)?;
    settle(
        &[&conditions.rests],
        true,
        conditions.load.magnitude(),
        |springs| {
            let mut now = Conditions {
                rests: Rests::default(),
                ..conditions.clone()
            };
            now.springs.add(&springs[0]);
            solve_once(stiffness, &now, bounds)
        },
        |why| {
            matches!(
                why,
                ConditionError::Fe(FeError::Solve(SolveError::NotPositiveDefinite))
            )
        },
        |s: &StaticSolution, _, n| {
            let at = 3 * n as usize;
            std::array::from_fn(|k| s.displacement[at + k])
        },
    )
}

fn solve_once(
    stiffness: &Csr,
    conditions: &Conditions,
    bounds: &Bounds,
) -> Result<StaticSolution, ConditionError> {
    let load = conditions.load.values();
    let reduction = Reduction::new(stiffness.nrows / 3, &conditions.supports)?;
    let matrix = reduction.matrix(stiffness, &conditions.springs)?;
    // What the enforced displacements alone leave to the free directions.
    let start = reduction.enforced();
    let rest = missing(stiffness, conditions, start, load)?;
    let mut displacement = start.to_vec();
    if reduction.unknowns() > 0 {
        let forces = reduction.forces(&rest)?;
        let analysis = Analysis::of(&matrix).map_err(FeError::Solve)?;
        if analysis.bytes() > bounds.memory {
            return Err(FeError::Solve(SolveError::TooLarge(analysis.bytes())).into());
        }
        let q = analysis
            .factor(&matrix, bounds.stopped)
            .and_then(|c| c.solve(&forces))
            .map_err(FeError::Solve)?;
        for (u, z) in displacement.iter_mut().zip(reduction.expand(&q)?) {
            *u += z;
        }
    }
    let left = missing(stiffness, conditions, &displacement, load)?;
    let reaction: Vec<f64> = left.iter().map(|x| -x).collect();
    Ok(StaticSolution {
        reaction: LoadVector::from_values(reduction.along_held(&reaction)?)
            .checked("the solution")?,
        spring: conditions.springs.force(&displacement)?,
        displacement,
    })
}

/// `load + springs - K u`: the force the nodes lack for equilibrium.
fn missing(
    stiffness: &Csr,
    conditions: &Conditions,
    u: &[f64],
    load: &[f64],
) -> Result<Vec<f64>, ConditionError> {
    if load.len() != u.len() {
        return Err(ConditionError::WrongLength {
            expected: u.len(),
            got: load.len(),
        });
    }
    let mut out = vec![0.0; u.len()];
    stiffness.matvec(u, &mut out);
    let spring = conditions.springs.force(u)?;
    for ((x, f), s) in out.iter_mut().zip(load).zip(spring.values()) {
        *x = f + s - *x;
    }
    Ok(out)
}
