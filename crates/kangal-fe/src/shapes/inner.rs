// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bricks with 8 nodes that can bend: three displacements inside the element,
//! `1 - r²`, `1 - s²` and `1 - t²`, in each direction. No neighbour sees them,
//! so they are taken out of the equations of the element. Their slopes are
//! taken with the shape of its middle, so that a constant stress does no work
//! on them and any mesh passes the patch test (Taylor, Beresford and Wilson
//! 1976, after Wilson's modes of 1973). Design: `docs/design/element-shapes.md`.

use super::stiffness::{add_stiffness, add_strain};
use kangal_field::solid::{centre, stiffness_rule, Local, Solid, SolidPoint};
use kangal_field::vec3::V3;

const NODES: usize = 8;
/// The unknowns of the nodes, and with those of the modes.
const OUTER: usize = 3 * NODES;
const ALL: usize = OUTER + 9;

/// The gradients of nodes and modes at `p`; `middle` holds the values at the
/// centre.
fn gradients(at: &SolidPoint, middle: &SolidPoint, p: Local) -> [V3; NODES + 3] {
    let mut out = [[0.0; 3]; NODES + 3];
    out[..NODES].copy_from_slice(&at.gradient[..NODES]);
    for k in 0..3 {
        let slope = -2.0 * p[k] * middle.det / at.det;
        out[NODES + k] = middle.axes[k].map(|x| slope * x);
    }
    out
}

/// The stiffness of nodes and modes after the modes, the last first, are
/// taken out. The rows of the modes then say how each follows from what comes
/// before it.
fn reduced(solid: &Solid, d: &[[f64; 6]; 6]) -> Option<Vec<f64>> {
    let middle = solid.at(centre(solid.ty))?;
    let mut k = vec![0.0; ALL * ALL];
    for (p, w) in stiffness_rule(solid.ty) {
        let at = solid.at(p)?;
        add_stiffness(&mut k, &gradients(&at, &middle, p), d, w * at.det);
    }
    for last in (OUTER..ALL).rev() {
        let (before, own) = k.split_at_mut(last * ALL);
        let own = &own[..=last];
        let pivot = own[last];
        if !(pivot > 0.0 && pivot.is_finite()) {
            return None;
        }
        for row in before.chunks_exact_mut(ALL) {
            let part = row[last] / pivot;
            for (to, from) in row[..last].iter_mut().zip(own) {
                *to -= part * from;
            }
        }
    }
    Some(k)
}

pub(super) fn stiffness(solid: &Solid, d: &[[f64; 6]; 6]) -> Option<Vec<f64>> {
    let all = reduced(solid, d)?;
    let rows = all.chunks_exact(ALL).take(OUTER);
    Some(rows.flat_map(|row| row[..OUTER].iter().copied()).collect())
}

/// The strains at `places` when the nodes move by `u`, inner modes included.
pub(super) fn strains(
    solid: &Solid,
    d: &[[f64; 6]; 6],
    u: &[V3],
    places: impl Iterator<Item = Local>,
) -> Option<Vec<[f64; 6]>> {
    let k = reduced(solid, d)?;
    let mut moves: Vec<f64> = u.iter().take(NODES).flatten().copied().collect();
    if moves.len() != OUTER {
        return None;
    }
    for mode in OUTER..ALL {
        let row = &k[mode * ALL..][..=mode];
        let force: f64 = row.iter().zip(&moves).map(|(k, u)| k * u).sum();
        moves.push(-force / row[mode]);
    }
    let middle = solid.at(centre(solid.ty))?;
    places
        .map(|p| {
            let at = solid.at(p)?;
            let mut strain = [0.0; 6];
            let moves = moves.chunks_exact(3).map(|u| [u[0], u[1], u[2]]);
            for (g, u) in gradients(&at, &middle, p).into_iter().zip(moves) {
                add_strain(&mut strain, g, u);
            }
            Some(strain)
        })
        .collect()
}
