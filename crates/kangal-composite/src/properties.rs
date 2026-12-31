// SPDX-License-Identifier: AGPL-3.0-or-later
//! A laminate seen as one material.

use crate::error::CompositeError;
use crate::laminate::Laminate;
use crate::matrix::Matrix6;
use crate::response::Surroundings;
use crate::stack::Stack;
use crate::PlyMaterial;

/// Of an even plate of the same thickness that answers to forces, or to
/// moments, as the laminate does while it is free to bend and stretch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EngineeringConstants {
    pub ex: f64,
    pub ey: f64,
    pub gxy: f64,
    pub nuxy: f64,
    /// Shear strain over the strain of a pull along x, and along y.
    pub shear_of_pull: [f64; 2],
}

fn constants(soft: &Matrix6, first: usize, by: f64) -> EngineeringConstants {
    let s = |i: usize, j: usize| soft[first + i][first + j];
    EngineeringConstants {
        ex: 1.0 / (by * s(0, 0)),
        ey: 1.0 / (by * s(1, 1)),
        gxy: 1.0 / (by * s(2, 2)),
        nuxy: -s(1, 0) / s(0, 0),
        shear_of_pull: [s(2, 0) / s(0, 0), s(2, 1) / s(1, 1)],
    }
}

/// The constants for a pull in one direction.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PolarPoint {
    /// Degrees.
    pub angle: f64,
    pub plane: EngineeringConstants,
    pub bending: EngineeringConstants,
}

impl Laminate {
    /// In its plane, under forces.
    pub fn plane_constants(&self) -> Result<EngineeringConstants, CompositeError> {
        let t = self.thickness();
        Ok(constants(&self.stiffness().compliance(t)?, 0, t))
    }

    /// In bending, under moments.
    pub fn bending_constants(&self) -> Result<EngineeringConstants, CompositeError> {
        let t = self.thickness();
        let soft = self.stiffness().compliance(t)?;
        Ok(constants(&soft, 3, t * t * t / 12.0))
    }

    /// Strain `x y xy` and curvature per kelvin of the laminate left alone.
    pub fn expansion(&self) -> Result<[f64; 6], CompositeError> {
        let around = Surroundings {
            warmer: 1.0,
            moisture: 0.0,
            shrunk: false,
        };
        let r = self.response(&Default::default(), &around)?;
        let ([x, y, xy], [kx, ky, kxy]) = (r.strain, r.curvature);
        Ok([x, y, xy, kx, ky, kxy])
    }
}

/// The constants in `count` directions around the circle, for a polar plot.
pub fn polar(
    stack: &Stack,
    materials: &[PlyMaterial],
    count: usize,
) -> Result<Vec<PolarPoint>, CompositeError> {
    (0..count)
        .map(|n| {
            let angle = 360.0 * n as f64 / count as f64;
            let turned = Laminate::new(&stack.turned(-angle), materials)?;
            Ok(PolarPoint {
                angle,
                plane: turned.plane_constants()?,
                bending: turned.bending_constants()?,
            })
        })
        .collect()
}
