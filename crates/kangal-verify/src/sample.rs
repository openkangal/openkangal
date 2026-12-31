// SPDX-License-Identifier: AGPL-3.0-or-later
//! Reading numbers from the nodes: means over a place, stresses in the
//! directions of a cylinder or a ball, resultants.

use crate::engine::Fields;
use crate::VerifyError;
use glam::DVec3;

/// Nodes this close to a place are on it, mm.
const NEAR: f64 = 1e-6;

pub fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < NEAR
}

/// The mean of `value` over the nodes for which `at` holds; `place` names
/// them when there is none.
pub fn mean(
    f: &Fields,
    place: &'static str,
    at: impl Fn(DVec3) -> bool,
    value: impl Fn(usize) -> f64,
) -> Result<f64, VerifyError> {
    let (mut sum, mut count) = (0.0, 0usize);
    for (i, &p) in f.nodes.iter().enumerate() {
        if at(p) {
            sum += value(i);
            count += 1;
        }
    }
    if count == 0 {
        return Err(VerifyError::NothingToMeasure(place));
    }
    Ok(sum / count as f64)
}

/// The distance from the z axis.
pub fn radius(p: DVec3) -> f64 {
    p.x.hypot(p.y)
}

/// The traction of stress `s` (xx yy zz yz xz xy) on the plane with normal
/// `n`.
pub fn traction(s: &[f64; 6], n: DVec3) -> DVec3 {
    DVec3::new(
        s[0] * n.x + s[5] * n.y + s[4] * n.z,
        s[5] * n.x + s[1] * n.y + s[3] * n.z,
        s[4] * n.x + s[3] * n.y + s[2] * n.z,
    )
}

/// The direction of rising angle about the z axis at `p`.
pub fn around_z(p: DVec3) -> DVec3 {
    DVec3::new(-p.y, p.x, 0.0) / radius(p)
}

/// The hoop stress about the z axis at `p`.
pub fn hoop(s: &[f64; 6], p: DVec3) -> f64 {
    let t = around_z(p);
    traction(s, t).dot(t)
}

/// The mean of the two stresses along a sphere about the origin at `p`.
pub fn hoop_of_ball(s: &[f64; 6], p: DVec3) -> f64 {
    let n = p.normalize();
    0.5 * (s[0] + s[1] + s[2] - traction(s, n).dot(n))
}

/// The moment of `forces` at `nodes` about the origin.
pub fn moment(nodes: &[DVec3], forces: &[DVec3]) -> DVec3 {
    nodes.iter().zip(forces).map(|(p, f)| p.cross(*f)).sum()
}

#[cfg(test)]
#[path = "sample_tests.rs"]
mod tests;
