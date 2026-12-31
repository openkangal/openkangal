// SPDX-License-Identifier: AGPL-3.0-or-later
//! Density and viscosity follow the temperature and the shear of the last round.

use super::{rate, Fluids};
use crate::scheme::Cells;
use crate::solve::friction::slip;
use crate::solve::{Edges, Medium, Meets, State};
use glam::DMat3;

/// The temperatures in the cells and on the boundary, those of the fluid first, and what
/// passes the boundary, kg/s; `None` before anything flows.
pub(crate) struct Now<'a> {
    pub t: &'a [f64],
    pub at: &'a [f64],
    pub passes: Option<&'a [f64]>,
    /// The density over that of the fluid where gases mix, in the cells and of what enters.
    pub lighter: Option<(&'a [f64], &'a [f64])>,
}

impl Now<'_> {
    /// Whether fluid from outside is at a piece.
    fn enters(&self, edges: &Edges, i: usize) -> bool {
        let m = edges.meets[i];
        m.is_opening() && (!m.is_free() || self.passes.is_none_or(|p| p[i] < 0.0))
    }
}

/// Takes the part `relax` of the new density, and the whole of the new viscosity where
/// nothing is sheared. Gives by how much the pressure of a closed room of gas is higher
/// than at the start, as a factor.
pub(crate) fn follow(
    fluids: &Fluids,
    cells: &Cells,
    edges: &Edges,
    now: &Now,
    relax: f64,
    medium: &mut Medium,
) -> Option<f64> {
    let mut new: Vec<f64> = (0..cells.count())
        .map(|i| fluids.of(i).density(now.t[i]) * now.lighter.map_or(1.0, |l| l.0[i]))
        .collect();
    let pressed = fluids.held().map(|held| {
        let mass: f64 = new.iter().zip(cells.volume).map(|(d, v)| d * v).sum();
        held / mass
    });
    if let Some(by) = pressed {
        new.iter_mut().for_each(|d| *d *= by);
    }
    for (i, (old, new)) in medium.density.iter_mut().zip(new).enumerate() {
        *old += relax * (new - *old);
        let kind = fluids.of(i);
        if kind.changes.shear.is_none() {
            medium.viscosity[i] = kind.viscosity(now.t[i]);
        }
    }
    medium.spread(cells);
    for (i, c, _) in cells.outer() {
        let kind = fluids.of(c);
        let enters = now.enters(edges, i);
        let brought = edges.entering[i].temperature;
        medium.density_at[i] = if enters {
            kind.density(brought) * now.lighter.map_or(1.0, |l| l.1[i])
        } else {
            medium.density[c]
        };
        if kind.changes.shear.is_none() {
            medium.viscosity_at[i] = kind.viscosity(match enters {
                true => brought,
                // Of the film between the wall and the middle of the cell.
                false => 0.5 * (now.t[c] + now.at[i]),
            });
        }
    }
    pressed
}

/// The viscosity of what is sheared, as fast as it is now; `t` in the cells and on the
/// boundary, where there is heat. Gives by how much it still changes: the mean over the
/// volume of the logarithm of new over old.
pub(crate) fn thin(
    fluids: &Fluids,
    cells: &Cells,
    edges: &Edges,
    (s, turn): (&State, &[DMat3]),
    t: Option<(&[f64], &[f64])>,
    medium: &mut Medium,
) -> f64 {
    let (mut moved, mut over) = (0.0, 0.0);
    // Half of the way on a logarithmic scale: the laws go over many powers of ten.
    let nearer = |old: &mut f64, new: f64| *old = (*old * new).sqrt();
    for i in 0..cells.count() {
        let kind = fluids.of(i);
        if kind.changes.shear.is_some() {
            let warm = t.map_or(0.0, |t| t.0[i]);
            let new = kind.sheared(warm, rate(&turn[i]));
            moved += (new / medium.viscosity[i]).ln().abs() * cells.volume[i];
            over += cells.volume[i];
            nearer(&mut medium.viscosity[i], new);
        }
    }
    for (i, a, b, s) in cells.inner() {
        if fluids.of(a).changes.shear.is_some() {
            medium.viscosity_face[i] = s.mean(medium.viscosity[a], medium.viscosity[b]);
        }
    }
    for (i, c, shape) in cells.outer() {
        let kind = fluids.of(c);
        if kind.changes.shear.is_none() {
            continue;
        }
        match edges.meets[i] {
            Meets::Wall(v) => {
                let fast = slip(shape, s.u[c], &turn[c], v, false).length() / shape.apart;
                let warm = t.map_or(0.0, |t| 0.5 * (t.0[c] + t.1[i]));
                nearer(&mut medium.viscosity_at[i], kind.sheared(warm, fast));
            }
            _ => medium.viscosity_at[i] = medium.viscosity[c],
        }
    }
    if over > 0.0 {
        moved / over
    } else {
        0.0
    }
}
