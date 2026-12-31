// SPDX-License-Identifier: AGPL-3.0-or-later
//! The linear static solution. Design: `docs/design/simulation-core.md`.

use crate::assembly::{poll, stiffness, Graph};
use crate::directions::Laws;
use crate::elements::{solids, Points};
use crate::slide::{turn_vector, Axes};
use crate::system::{Equations, Held, SolveOptions};
use crate::{element, load_vector, FeError, Problem};
use kangal_field::Mesh;
use kangal_linsolve::Operator;

/// Displacements (3 per node) and reaction forces (3 per node; non-zero only
/// at restrained dofs, equal to `K u - f`).
#[derive(Clone, Debug)]
pub struct Solution {
    pub displacement: Vec<f64>,
    pub reaction: Vec<f64>,
}

/// Linear static solve by factorisation.
pub fn solve(mesh: &Mesh, problem: &Problem) -> Result<Solution, FeError> {
    solve_with(mesh, problem, &SolveOptions::default())
}

/// Linear static solve, by factorisation or iteration as `options` say.
pub fn solve_with(
    mesh: &Mesh,
    problem: &Problem,
    options: &SolveOptions,
) -> Result<Solution, FeError> {
    let none = &mut |_: &[f64]| Ok::<Vec<f64>, FeError>(Vec::new());
    Ok(solve_and(mesh, problem, options, none)?.0)
}

/// Forces, three per node, that follow from the displacements.
pub type Follows<'a> = dyn FnMut(&[f64]) -> Result<Vec<f64>, FeError> + 'a;

/// [`solve_with`], and with the same factor what the forces `then` makes of
/// the displacements move where nothing is held away from 0: an adjoint.
/// Empty when it gives none.
pub fn solve_and(
    mesh: &Mesh,
    problem: &Problem,
    options: &SolveOptions,
    then: &mut Follows,
) -> Result<(Solution, Vec<f64>), FeError> {
    solids(mesh)?;
    let held = Held::of(mesh, problem)?;
    let mut f = load_vector(mesh, problem)?;
    turn_vector(&mut f, &held.axes, Axes::to_local);

    let laws = problem.laws(mesh)?;
    let graph = Graph::of(mesh)?;
    let k = stiffness(mesh, &laws, &held.axes, &graph, options.stopped)?;
    drop(graph);

    // K_ff u_f = f_f - K_fc u_c
    let mut b = f.clone();
    if held.value.iter().any(|v| *v != 0.0) {
        let mut moved = vec![0.0; b.len()];
        k.apply(&held.value, &mut moved);
        for (b, m) in b.iter_mut().zip(moved) {
            *b -= m;
        }
    }
    for (b, fixed) in b.iter_mut().zip(&held.fixed) {
        if *fixed {
            *b = 0.0;
        }
    }
    let mut u = held.value.clone();
    let any_free = held.fixed.iter().any(|fixed| !fixed);
    let equations = any_free.then(|| Equations::new(mesh, k, &held, options));
    let equations = equations.transpose()?;
    if let Some(equations) = &equations {
        for (u, x) in u.iter_mut().zip(equations.solve(&b, options.stopped)?) {
            *u += x;
        }
    }
    turn_vector(&mut u, &held.axes, Axes::to_global);
    let mut after = then(&u)?;
    if !after.is_empty() {
        if after.len() != u.len() {
            return Err(FeError::BadReference);
        }
        turn_vector(&mut after, &held.axes, Axes::to_local);
        let free = after.iter().zip(&held.fixed);
        let free: Vec<f64> = free.map(|(v, held)| if *held { 0.0 } else { *v }).collect();
        after = match &equations {
            Some(equations) => equations.solve(&free, options.stopped)?,
            None => vec![0.0; u.len()],
        };
        turn_vector(&mut after, &held.axes, Axes::to_global);
    }
    drop(equations);

    let mut reaction = forces_at_held(mesh, &laws, &held, &u, options.stopped)?;
    turn_vector(&mut reaction, &held.axes, Axes::to_local);
    for ((r, f), fixed) in reaction.iter_mut().zip(&f).zip(&held.fixed) {
        *r = if *fixed { *r - f } else { 0.0 };
    }
    turn_vector(&mut reaction, &held.axes, Axes::to_global);
    let solution = Solution {
        displacement: u,
        reaction,
    };
    Ok((solution, after))
}

/// `K u` in global axes, right at the nodes with a fixed direction only: from
/// the elements at them, as the whole matrix has lost their equations.
fn forces_at_held(
    mesh: &Mesh,
    laws: &Laws,
    held: &Held,
    u: &[f64],
    stopped: &dyn Fn() -> bool,
) -> Result<Vec<f64>, FeError> {
    let points = Points::of(mesh);
    let mut out = vec![0.0; u.len()];
    for (e, ty, conn) in mesh.elements() {
        poll(e, stopped)?;
        let at = |n: u32| 3 * n as usize;
        if !conn
            .iter()
            .any(|&n| held.fixed[at(n)..at(n) + 3].contains(&true))
        {
            continue;
        }
        let mut ke =
            element::stiffness_in(ty, &mesh.nodes, conn, &laws.stiffness(e), points.alone(e))
                .ok_or(FeError::BadElement(e))?;
        laws.add_inside(e, &mut ke);
        let ue: Vec<f64> = conn
            .iter()
            .flat_map(|&n| u[at(n)..at(n) + 3].to_vec())
            .collect();
        for (r, row) in ke.chunks_exact(ue.len()).enumerate() {
            let force: f64 = row.iter().zip(&ue).map(|(k, u)| k * u).sum();
            out[at(conn[r / 3]) + r % 3] += force;
        }
    }
    Ok(out)
}
