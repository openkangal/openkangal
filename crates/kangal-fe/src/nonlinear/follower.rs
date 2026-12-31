// SPDX-License-Identifier: AGPL-3.0-or-later
//! A pressure that stays square to a face as it moves and acts on its present
//! area. Design: `docs/design/nonlinear.md`, "Large displacements".

use super::setup::Follower;
use super::solid::Solid;
use crate::element::{face_force, FaceValue};

pub(super) struct Push {
    /// On the freedoms of the element.
    pub force: Vec<f64>,
    /// What it adds to the stiffness; empty when not asked for.
    pub stiffness: Vec<f64>,
}

/// The force of a follower with `factor` at the displacements `u`. Its change
/// is made symmetric: what is left out acts only along the edge of the loaded
/// faces and costs an iteration at most.
pub(super) fn push(solid: &Solid, f: &Follower, factor: f64, u: &[f64], stiffness: bool) -> Push {
    let nodes = solid.element(f.element);
    let moved = solid.moved(u, f.element);
    let mut x: Vec<[f64; 3]> = nodes
        .iter()
        .map(|&n| solid.mesh.nodes[n as usize])
        .collect();
    for (x, u) in x.iter_mut().zip(&moved) {
        (0..3).for_each(|k| x[k] += u[k]);
    }
    let ty = solid.kind(f.element).ty;
    let on_face = ty.face_nodes(f.face);
    let local: Vec<u32> = (0..nodes.len() as u32).collect();
    let size = 3 * nodes.len();
    let at = |x: &[[f64; 3]]| {
        let mut force = vec![0.0; size];
        let value = FaceValue::Pressure(factor * f.pressure);
        face_force(ty, x, &local, f.face, value, &mut force);
        force
    };
    let force = at(&x);
    let mut out = vec![0.0; if stiffness { size * size } else { 0 }];
    if stiffness {
        // The force is a square of the places, so the difference over any
        // distance is its derivative.
        let step = (force.iter().fold(0.0f64, |m, v| m.max(v.abs())) > 0.0)
            .then(|| distance(&x))
            .unwrap_or(0.0);
        for c in 0..size {
            if step == 0.0 || !on_face.contains(&(c / 3)) {
                continue;
            }
            let was = x[c / 3][c % 3];
            x[c / 3][c % 3] = was + step;
            let ahead = at(&x);
            x[c / 3][c % 3] = was - step;
            let behind = at(&x);
            x[c / 3][c % 3] = was;
            for r in 0..size {
                let slope = -0.25 * (ahead[r] - behind[r]) / step;
                out[r * size + c] += slope;
                out[c * size + r] += slope;
            }
        }
    }
    Push {
        force,
        stiffness: out,
    }
}

fn distance(x: &[[f64; 3]]) -> f64 {
    (0..3).map(|k| (x[1][k] - x[0][k]).abs()).sum()
}
