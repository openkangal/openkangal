// SPDX-License-Identifier: AGPL-3.0-or-later
//! The displacement and stress next to the front of a crack in plane strain
//! with a K of 1 in one mode (M. L. Williams 1957; the formulas as in
//! T. L. Anderson, "Fracture Mechanics", tables 2.1 and 2.2). Axis 0 points
//! out of the crack, axis 1 square to its faces, axis 2 along the front.

use std::f64::consts::PI;

pub(super) type Grid = [[f64; 3]; 3];

#[derive(Clone, Copy, Debug)]
pub(super) struct Tip {
    pub(super) moves: [f64; 3],
    /// Row: which displacement, column: along which axis.
    pub(super) slopes: Grid,
    pub(super) stress: Grid,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Elastic {
    pub(super) young: f64,
    pub(super) poisson: f64,
}

impl Elastic {
    pub(super) fn shear(&self) -> f64 {
        0.5 * self.young / (1.0 + self.poisson)
    }

    /// Of a body that cannot give way along the front.
    pub(super) fn plane_strain(&self) -> f64 {
        self.young / (1.0 - self.poisson * self.poisson)
    }

    /// The stress of a strain given as slopes.
    pub(super) fn stress(&self, slopes: &Grid, free: f64) -> Grid {
        let nu = self.poisson;
        let lame = self.young * nu / ((1.0 + nu) * (1.0 - 2.0 * nu));
        let mu = self.shear();
        let volume = slopes[0][0] + slopes[1][1] + slopes[2][2] - 3.0 * free;
        std::array::from_fn(|i| {
            std::array::from_fn(|j| {
                let own = mu * (slopes[i][j] + slopes[j][i]);
                match i == j {
                    true => own - 2.0 * mu * free + lame * volume,
                    false => own,
                }
            })
        })
    }
}

/// `mode` 0, 1 and 2 for K1, K2 and K3, at `r` from the front and `angle`
/// from the way out of the crack.
pub(super) fn tip(mode: usize, r: f64, angle: f64, of: &Elastic) -> Tip {
    let (mu, nu) = (of.shear(), of.poisson);
    let kappa = 3.0 - 4.0 * nu;
    let (s, c) = (0.5 * angle).sin_cos();
    let (s3, c3) = (1.5 * angle).sin_cos();
    let (sin, cos) = angle.sin_cos();
    let q = 1.0 / (2.0 * PI * r).sqrt();
    let mut stress = [[0.0; 3]; 3];
    match mode {
        0 => {
            stress[0][0] = q * c * (1.0 - s * s3);
            stress[1][1] = q * c * (1.0 + s * s3);
            stress[0][1] = q * s * c * c3;
        }
        1 => {
            stress[0][0] = -q * s * (2.0 + c * c3);
            stress[1][1] = q * s * c * c3;
            stress[0][1] = q * c * (1.0 - s * s3);
        }
        _ => {
            stress[0][2] = -q * s;
            stress[1][2] = q * c;
        }
    }
    stress[2][2] = nu * (stress[0][0] + stress[1][1]);
    stress[1][0] = stress[0][1];
    stress[2][0] = stress[0][2];
    stress[2][1] = stress[1][2];
    // Each displacement is `a √r f(angle)`; `f` and how it changes.
    let a = (r / (2.0 * PI)).sqrt() / (2.0 * mu);
    let (s2, c2) = (2.0 * s * s, 2.0 * c * c);
    let parts: [(f64, f64); 3] = match mode {
        0 => [
            (
                c * (kappa - 1.0 + s2),
                -0.5 * s * (kappa - 1.0 + s2) + 2.0 * s * c * c,
            ),
            (
                s * (kappa + 1.0 - c2),
                0.5 * c * (kappa + 1.0 - c2) + 2.0 * s * s * c,
            ),
            (0.0, 0.0),
        ],
        1 => [
            (
                s * (kappa + 1.0 + c2),
                0.5 * c * (kappa + 1.0 + c2) - 2.0 * s * s * c,
            ),
            (
                -c * (kappa - 1.0 - s2),
                0.5 * s * (kappa - 1.0 - s2) + 2.0 * s * c * c,
            ),
            (0.0, 0.0),
        ],
        _ => [(0.0, 0.0), (0.0, 0.0), (4.0 * s, 2.0 * c)],
    };
    let slopes = parts.map(|(f, turned)| {
        let (along, around) = (0.5 * a * f / r, a * turned / r);
        [along * cos - around * sin, along * sin + around * cos, 0.0]
    });
    Tip {
        moves: parts.map(|(f, _)| a * f),
        slopes,
        stress,
    }
}
