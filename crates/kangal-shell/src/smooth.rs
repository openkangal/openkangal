// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which corners of shell elements share their values: those at one point with
//! the same layers, on the same side of a kink.

use crate::model::Model;
use crate::result::ShellState;
use glam::DVec3;

/// Neighbours whose normals differ by less than this share their values.
const SMOOTH: f64 = 0.94;

#[derive(Clone, Debug)]
pub(crate) struct Shared {
    pub point: u32,
    pub layers: usize,
    /// The sum of the normals of the elements there.
    pub normal: DVec3,
    pub count: f64,
}

#[derive(Clone, Debug)]
pub(crate) struct Smooth {
    pub shared: Vec<Shared>,
    /// For each shell element the place of its corners in `shared`.
    pub corners: Vec<[u32; 4]>,
}

impl Smooth {
    pub fn new(model: &Model, states: &[ShellState]) -> Smooth {
        let mut at: Vec<Vec<u32>> = vec![Vec::new(); model.points.len()];
        let mut shared: Vec<Shared> = Vec::new();
        let mut corners = Vec::with_capacity(model.shells.len());
        for (shell, state) in model.shells.iter().zip(states) {
            let mut own = [0u32; 4];
            for (a, point) in shell.corners().iter().enumerate() {
                let normal = state.corner(a).frame[2];
                let same = at[*point as usize].iter().copied().find(|n| {
                    let s = &shared[*n as usize];
                    s.layers == shell.layers && s.normal.normalize().dot(normal) > SMOOTH
                });
                let n = same.unwrap_or_else(|| {
                    let n = shared.len() as u32;
                    at[*point as usize].push(n);
                    shared.push(Shared {
                        point: *point,
                        layers: shell.layers,
                        normal: DVec3::ZERO,
                        count: 0.0,
                    });
                    n
                });
                let s = &mut shared[n as usize];
                s.normal += normal;
                s.count += 1.0;
                own[a] = n;
            }
            corners.push(own);
        }
        Smooth { shared, corners }
    }
}
