// SPDX-License-Identifier: AGPL-3.0-or-later
//! The eddies too small for the cells, where the large ones are followed in time
//! (docs/design/flow-large-eddies.md).
//!
//! F. Nicoud, F. Ducros, Subgrid-scale stress modelling based on the square of the velocity
//! gradient tensor, Flow, Turbulence and Combustion 62 (1999). The viscosity they add is
//! nothing in plain shear and dies away as the third power of the distance at a wall, so it
//! needs neither that distance nor damping.

use crate::parallel;
use glam::{DMat3, DVec3};

/// Of the energy: `k = (nu / (0.094 D))^2`, from the usual spectrum of small eddies.
const ENERGY: f64 = 0.094;

pub(crate) struct Unseen {
    /// Times the size of a cell it is how far they mix.
    factor: f64,
    /// Added in the cells, Pa s.
    pub viscosity: Vec<f64>,
    /// Theirs, m²/s².
    pub energy: Vec<f64>,
}

impl Unseen {
    pub fn new(factor: f64, cells: usize) -> Unseen {
        Unseen {
            factor,
            viscosity: vec![0.0; cells],
            energy: vec![0.0; cells],
        }
    }

    /// `turn`: the gradient of the velocity.
    pub fn follow(&mut self, volume: &[f64], turn: &[DMat3], density: &[f64]) {
        let both = parallel::collect(volume.len(), 200, |i| {
            let size = volume[i].cbrt();
            let nu = (self.factor * size).powi(2) * stirs(&turn[i]);
            [density[i] * nu, (nu / (ENERGY * size)).powi(2)]
        });
        for (i, [viscosity, energy]) in both.into_iter().enumerate() {
            self.viscosity[i] = viscosity;
            self.energy[i] = energy;
        }
    }
}

/// The added viscosity over the square of the mixing length, 1/s.
fn stirs(turn: &DMat3) -> f64 {
    let half = |m: DMat3| (m + m.transpose()) * 0.5;
    let square = |m: DMat3| m.to_cols_array().iter().map(|v| v * v).sum::<f64>();
    let twice = *turn * *turn;
    let trace = twice.x_axis.x + twice.y_axis.y + twice.z_axis.z;
    let bends = square(half(twice) - DMat3::from_diagonal(DVec3::splat(trace / 3.0)));
    let strains = square(half(*turn));
    let below = strains.powf(2.5) + bends.powf(1.25);
    if below > 0.0 {
        bends.powf(1.5) / below
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(a: [f64; 3], b: [f64; 3], c: [f64; 3]) -> DMat3 {
        DMat3::from_cols_array_2d(&[a, b, c]).transpose()
    }

    #[test]
    fn slopes_give_what_was_done_by_hand() {
        let none = [0.0; 3];
        for (turn, by_hand) in [
            (rows([0.0, 1.0, 0.0], none, none), 0.0),
            (rows([0.0, -1.0, 0.0], [1.0, 0.0, 0.0], none), 0.903_602),
            (
                DMat3::from_diagonal(DVec3::new(1.0, -1.0, 0.0)),
                0.086_964_2,
            ),
            (
                DMat3::from_diagonal(DVec3::new(1.0, -0.5, -0.5)),
                0.075_313_2,
            ),
            (
                rows([0.3, 1.0, 0.2], [-0.4, 0.1, 0.5], [0.6, -0.7, -0.4]),
                0.524_954,
            ),
        ] {
            let found = stirs(&turn);
            assert!((found - by_hand).abs() < 1e-6, "{turn}: {found}");
        }
        assert_eq!(stirs(&DMat3::ZERO), 0.0);
    }

    /// Of a flow that sticks to a wall, `u = (y + x y, -y²/2, z y)` made free of sources, it dies
    /// away as the third power of the distance.
    #[test]
    fn it_dies_away_at_a_wall() {
        let at = |y: f64| {
            let (x, z) = (0.3, 0.2);
            // u = (y + x y, -y², y z): d/dx y + d/dy -2 y + d/dz y = 0.
            stirs(&rows([y, 1.0 + x, 0.0], [0.0, -2.0 * y, 0.0], [0.0, z, y]))
        };
        let power = (at(2e-4) / at(1e-4)).log2();
        assert!((power - 3.0).abs() < 0.01, "{power}");
    }

    #[test]
    fn the_energy_follows_the_viscosity() {
        let mut own = Unseen::new(0.325, 1);
        let turn = rows([0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0; 3]);
        own.follow(&[8.0], &[turn], &[2.0]);
        let nu = (0.65f64).powi(2) * 0.903_602;
        assert!((own.viscosity[0] - 2.0 * nu).abs() < 1e-5);
        assert!((own.energy[0] - (nu / 0.188).powi(2)).abs() < 1e-4);
    }
}
