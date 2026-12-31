// SPDX-License-Identifier: AGPL-3.0-or-later
//! The solids of the problems, made with the kernel from a profile whose
//! curves name the faces, so a problem says "the face of curve 3" and never
//! guesses a face number.

use crate::VerifyError;
use glam::{DVec2, DVec3};
use kangal_kernel::brep::{FaceId, Solid};
use kangal_kernel::geom::Plane;
use kangal_kernel::prism::{prism, FaceTag};
use kangal_kernel::profile::{find_loops, regions, Curve2, Region};
use kangal_kernel::revolve::revolve;

/// A solid and what each of its faces came from.
pub struct Part {
    pub solid: Solid,
    tags: Vec<FaceTag>,
}

impl Part {
    /// The profile in the xy plane, extruded along z from 0 to `height`.
    pub fn extruded(profile: &[Curve2], height: f64) -> Result<Part, VerifyError> {
        Part::slab(profile, 0.0, height)
    }

    /// The profile in the xy plane, extruded along z between two heights.
    pub fn slab(profile: &[Curve2], from: f64, to: f64) -> Result<Part, VerifyError> {
        let plane = Plane {
            origin: DVec3::ZERO,
            x: DVec3::X,
            y: DVec3::Y,
        };
        let (solid, tags) = prism(&plane, &one_region(profile)?, from, to);
        Ok(Part { solid, tags })
    }

    /// The profile in the xz plane, turned about the z axis by `angle`
    /// (radians).
    pub fn turned(profile: &[Curve2], angle: f64) -> Result<Part, VerifyError> {
        let plane = Plane {
            origin: DVec3::ZERO,
            x: DVec3::X,
            y: DVec3::Z,
        };
        let (solid, tags) = revolve(&plane, &one_region(profile)?, DVec2::ZERO, DVec2::Y, angle)
            .map_err(|e| VerifyError::Geometry(e.to_string()))?;
        Ok(Part { solid, tags })
    }

    /// The face made by curve `curve` of the profile.
    pub fn side(&self, curve: usize) -> Result<FaceId, VerifyError> {
        self.face(|t| matches!(t, FaceTag::Side { curve: c } if *c == curve))
    }

    /// The flat face the profile starts from (the lower one of an extrusion).
    pub fn start(&self) -> Result<FaceId, VerifyError> {
        self.face(|t| matches!(t, FaceTag::StartCap { .. }))
    }

    /// The flat face the profile ends at.
    pub fn end(&self) -> Result<FaceId, VerifyError> {
        self.face(|t| matches!(t, FaceTag::EndCap { .. }))
    }

    fn face(&self, is: impl Fn(&FaceTag) -> bool) -> Result<FaceId, VerifyError> {
        (self.tags.iter().position(is))
            .ok_or_else(|| VerifyError::Geometry("a face of the profile is missing".into()))
    }
}

fn one_region(profile: &[Curve2]) -> Result<Vec<Region>, VerifyError> {
    let found = regions(&find_loops(profile, 1e-9));
    if found.len() == 1 {
        Ok(found)
    } else {
        Err(VerifyError::Geometry(format!(
            "the profile has {} regions instead of one",
            found.len()
        )))
    }
}

/// The closed polygon through `points`; curve `i` starts at point `i`.
pub fn polygon(points: &[[f64; 2]]) -> Vec<Curve2> {
    let next = points.iter().cycle().skip(1);
    (points.iter().zip(next))
        .map(|(&a, &b)| line(a.into(), b.into()))
        .collect()
}

/// The rectangle from the origin to (`x`, `y`); curves: 0 at y = 0, 1 at
/// `x`, 2 at `y`, 3 at x = 0.
pub fn rectangle(x: f64, y: f64) -> Vec<Curve2> {
    polygon(&[[0.0, 0.0], [x, 0.0], [x, y], [0.0, y]])
}

pub fn line(a: DVec2, b: DVec2) -> Curve2 {
    Curve2::Line { a, b }
}

pub fn circle(x: f64, y: f64, radius: f64) -> Curve2 {
    Curve2::Circle {
        center: DVec2::new(x, y),
        radius,
    }
}

/// The piece of a ring about the origin between the radii `a < b` and the
/// angles `from < to`; curves: 0 the radius at `from`, 1 the outer arc, 2 the
/// radius at `to`, 3 the inner arc.
pub fn ring_sector(a: f64, b: f64, from: f64, to: f64) -> Vec<Curve2> {
    let at = |r: f64, t: f64| DVec2::from_angle(t) * r;
    let arc = |r: f64| Curve2::Arc {
        center: DVec2::ZERO,
        start: at(r, from),
        end: at(r, to),
    };
    vec![
        line(at(a, from), at(b, from)),
        arc(b),
        line(at(b, to), at(a, to)),
        arc(a),
    ]
}

#[cfg(test)]
#[path = "geometry_tests.rs"]
mod tests;
