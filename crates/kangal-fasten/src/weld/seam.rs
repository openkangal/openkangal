// SPDX-License-Identifier: AGPL-3.0-or-later
//! A seam as a line with a throat, and the stress in the throat from the
//! forces along the line.

use crate::error::{positive, FastenError};
use glam::DVec3;
use std::f64::consts::FRAC_1_SQRT_2;

/// The shape of a seam.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeamKind {
    /// In the corner between two plates, with legs of the same length; the
    /// throat stands at 45° to both.
    Fillet,
    /// Between the edges of two plates, through the whole throat.
    Butt,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seam {
    pub kind: SeamKind,
    /// The thickness that carries, mm: of a fillet the height of its
    /// triangle, 0.7 times the leg.
    pub throat: f64,
}

/// The directions at a place of a seam: unit vectors. Of a fillet
/// [`Frame::across`] must point to the plate welded on: it tells which way
/// the throat stands, and so what is stress across it and what is shear.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub along: DVec3,
    /// Out of the plate the seam lies on.
    pub normal: DVec3,
}

impl Frame {
    /// The directions, made square to each other; `None` when they are one.
    pub fn new(along: DVec3, normal: DVec3) -> Option<Frame> {
        let along = along.try_normalize()?;
        let normal = normal.reject_from_normalized(along);
        // Rounding would give any direction.
        (normal.length() > 1e-6).then(|| Frame {
            along,
            normal: normal.normalize(),
        })
    }

    /// In the plate, square to the seam.
    pub fn across(&self) -> DVec3 {
        self.along.cross(self.normal)
    }
}

/// What passes through a seam at one place, for each mm of its length.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Forces {
    /// N/mm.
    pub force: DVec3,
    /// About the seam, N·mm/mm: it bends the throat.
    pub bending: f64,
}

/// The stresses in the throat, MPa.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Throat {
    /// Across the plane of the throat, without bending.
    pub normal: f64,
    /// Shear square to the seam, and along it.
    pub across: f64,
    pub along: f64,
    /// What bending adds at the root and takes off at the face, or the other
    /// way round.
    pub bending: f64,
}

impl Seam {
    /// A fillet weld with legs of this length.
    pub fn fillet_of_leg(leg: f64) -> Seam {
        Seam {
            kind: SeamKind::Fillet,
            throat: FRAC_1_SQRT_2 * leg,
        }
    }

    /// The stress in the throat under `forces`.
    ///
    /// The force and the plane: a fillet's throat is square to the direction
    /// half way between the two plates, a butt weld's to the plates.
    pub fn stress(&self, frame: &Frame, forces: &Forces) -> Result<Throat, FastenError> {
        let throat = positive(self.throat, "the throat of a seam")?;
        let (normal, across) = (
            forces.force.dot(frame.normal),
            forces.force.dot(frame.across()),
        );
        let (through, beside) = match self.kind {
            SeamKind::Fillet => (
                FRAC_1_SQRT_2 * (normal + across),
                FRAC_1_SQRT_2 * (normal - across),
            ),
            SeamKind::Butt => (across, normal),
        };
        Ok(Throat {
            normal: through / throat,
            across: beside / throat,
            along: forces.force.dot(frame.along) / throat,
            bending: 6.0 * forces.bending.abs() / (throat * throat),
        })
    }
}

impl Throat {
    /// The equivalent stress of von Mises, with bending added where it is
    /// worse.
    pub fn equivalent(&self) -> f64 {
        let normal = self.largest_normal();
        (normal * normal + 3.0 * (self.across * self.across + self.along * self.along)).sqrt()
    }

    /// The size of the stress across the throat where bending makes it
    /// largest.
    pub fn largest_normal(&self) -> f64 {
        self.normal.abs() + self.bending.abs()
    }
}

/// Force and moment on a whole seam about a point.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Resultant {
    pub force: DVec3,
    pub moment: DVec3,
    pub at: DVec3,
}

/// The middle of each piece of the line `path`, with its length: where the
/// forces of a seam are given.
pub fn stations(path: &[DVec3]) -> Vec<(DVec3, DVec3, f64)> {
    let piece = |w: &[DVec3]| {
        let d = w[1] - w[0];
        (d.length() > 0.0).then(|| (0.5 * (w[0] + w[1]), d.normalize(), d.length()))
    };
    path.windows(2).filter_map(piece).collect()
}

/// The forces along seams of any shape that belong to `load`, as if the
/// plates were rigid and the seam elastic: the seam as a line, an even part
/// and one that grows with the distance from its centre. The usual
/// calculation by hand. The seam takes the load off the attached part.
pub fn resultant(
    pieces: &[(DVec3, DVec3, f64)],
    load: &Resultant,
) -> Result<Vec<DVec3>, FastenError> {
    let length: f64 = pieces.iter().map(|p| p.2).sum();
    positive(length, "a seam with a length")?;
    let centre = pieces.iter().map(|p| p.2 * p.0).sum::<DVec3>() / length;
    // Second moments of the line, each piece with its own.
    let mut inertia = glam::DMat3::ZERO;
    for (at, along, long) in pieces {
        let r = *at - centre;
        let own = long * long * long / 12.0;
        let square = |v: DVec3| {
            glam::DMat3::from_diagonal(DVec3::splat(v.length_squared()))
                - glam::DMat3::from_cols(v * v.x, v * v.y, v * v.z)
        };
        inertia += square(r) * *long + square(*along) * own;
    }
    let moment = load.moment + (load.at - centre).cross(load.force);
    // A straight seam does not turn about itself.
    let (scale, about) = (
        inertia.x_axis.x + inertia.y_axis.y + inertia.z_axis.z,
        moment,
    );
    let turned = if inertia.determinant() > 1e-9 * scale.powi(3) {
        inertia.inverse() * about
    } else {
        let along = pieces[0].1;
        let out = about.reject_from_normalized(along);
        let still = (about - out).length();
        let arm = load.force.length() * length + about.length();
        crate::error::check(
            still <= 1e-9 * arm,
            "a load that turns a straight seam about itself",
        )?;
        out / (0.5 * scale)
    };
    let force = |p: &(DVec3, DVec3, f64)| load.force / length + turned.cross(p.0 - centre);
    Ok(pieces.iter().map(force).collect())
}
