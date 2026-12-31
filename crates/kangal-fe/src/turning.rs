// SPDX-License-Identifier: AGPL-3.0-or-later
//! How much of the moment of inertia turns with a mode: the counterpart of
//! `Vibration::participation` for the rotations. Design:
//! `docs/design/analysis-results-kept.md`, "Modes".

use crate::mass::Rule;
use crate::FeError;
use kangal_field::Mesh;

type Vec3 = [f64; 3];

fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// The mass matrix times something: `visit(a, b, m)` for every pair of
/// nodes of every element. `densities`: one per block, the last one also for
/// the blocks after it.
fn each_mass(
    mesh: &Mesh,
    densities: &[f64],
    mut visit: impl FnMut(usize, usize, f64),
) -> Result<(), FeError> {
    let last = *densities.last().ok_or(FeError::Unsupported)?;
    for (i, block) in mesh.blocks.iter().enumerate() {
        let rule = Rule::new(block.ty);
        let density = densities.get(i).copied().unwrap_or(last);
        for e in 0..block.len() {
            let conn = block.element(e);
            let own = rule.element(&mesh.nodes, conn);
            let own = own.ok_or(FeError::BadElement(e))?;
            for (a, row) in own.chunks_exact(conn.len()).enumerate() {
                for (b, m) in row.iter().enumerate() {
                    visit(conn[a] as usize, conn[b] as usize, density * m);
                }
            }
        }
    }
    Ok(())
}

/// For each of `shapes` (a displacement per node, of any size) the effective
/// moment of inertia about X, Y and Z through the centre of mass, as a part
/// of the whole one: 0 to 1.
pub fn turning_shares(
    mesh: &Mesh,
    densities: &[f64],
    shapes: &[&[Vec3]],
) -> Result<Vec<Vec3>, FeError> {
    if shapes.iter().any(|s| s.len() != mesh.nodes.len()) {
        return Err(FeError::BadReference);
    }
    // What each node weighs when the body moves as one, and its first
    // moment: rigid motions need no more.
    let mut weight = vec![0.0; mesh.nodes.len()];
    let mut first = vec![[0.0; 3]; mesh.nodes.len()];
    let mut own = vec![0.0; shapes.len()];
    each_mass(mesh, densities, |a, b, m| {
        weight[a] += m;
        for (f, x) in first[a].iter_mut().zip(mesh.nodes[b]) {
            *f += m * x;
        }
        for (own, shape) in own.iter_mut().zip(shapes) {
            let (u, v) = (shape[a], shape[b]);
            *own += m * (u[0] * v[0] + u[1] * v[1] + u[2] * v[2]);
        }
    })?;
    let mass: f64 = weight.iter().sum();
    let middle = [0, 1, 2].map(|i| first.iter().map(|f| f[i]).sum::<f64>() / mass);
    // Per node the first moment about the middle.
    let arms: Vec<Vec3> = (first.iter().zip(&weight))
        .map(|(f, w)| [0, 1, 2].map(|i| f[i] - w * middle[i]))
        .collect();
    let mut inertia = [0.0; 3];
    for (p, arm) in mesh.nodes.iter().zip(&arms) {
        let r = [0, 1, 2].map(|i| p[i] - middle[i]);
        for (i, total) in inertia.iter_mut().enumerate() {
            let (j, k) = ((i + 1) % 3, (i + 2) % 3);
            *total += r[j] * arm[j] + r[k] * arm[k];
        }
    }
    let share = |(shape, own): (&&[Vec3], &f64)| {
        let mut turned = [0.0; 3];
        for (arm, u) in arms.iter().zip(shape.iter()) {
            let t = cross(*arm, *u);
            turned.iter_mut().zip(t).for_each(|(s, t)| *s += t);
        }
        [0, 1, 2].map(|i| {
            let share = turned[i] * turned[i] / (own * inertia[i]);
            if share.is_finite() {
                share.min(1.0)
            } else {
                0.0
            }
        })
    };
    Ok(shapes.iter().zip(&own).map(share).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bar() -> Mesh {
        let along: Vec<f64> = (0..=8).map(|i| 5.0 * f64::from(i)).collect();
        kangal_field::generate::box_tet4(&along, &[0.0, 3.0, 6.0], &[0.0, 2.0, 4.0]).to_tet10()
    }

    #[test]
    fn a_body_that_turns_as_one_turns_with_all_its_inertia() {
        let mesh = bar();
        let middle = [20.0, 3.0, 2.0];
        for axis in 0..3 {
            let mut e = [0.0; 3];
            e[axis] = 0.01;
            let turned: Vec<Vec3> = (mesh.nodes.iter())
                .map(|p| cross(e, [0, 1, 2].map(|i| p[i] - middle[i])))
                .collect();
            let share = turning_shares(&mesh, &[7.8e-9], &[&turned]).unwrap()[0];
            for (i, s) in share.into_iter().enumerate() {
                let want = if i == axis { 1.0 } else { 0.0 };
                assert!((s - want).abs() < 1e-9, "{axis}: {share:?}");
            }
        }
    }

    #[test]
    fn a_body_that_only_moves_along_does_not_turn() {
        let mesh = bar();
        let moved = vec![[1.0, 2.0, -3.0]; mesh.nodes.len()];
        let share = turning_shares(&mesh, &[1.0], &[&moved]).unwrap()[0];
        assert!(share.iter().all(|s| *s < 1e-12), "{share:?}");
        assert!(turning_shares(&mesh, &[1.0], &[&moved[1..]]).is_err());
    }
}
