// SPDX-License-Identifier: AGPL-3.0-or-later
//! The axis a lens is round about, found from the face the light goes into,
//! and the bodies the axis goes through.

use super::super::given::{condition, Picked};
use crate::analysis_symbols::axis_of;
use crate::build::Shape;
use crate::engines::BodyOf;
use glam::DVec3;
use kangal_analysis::AnalysisError;
use std::collections::HashMap;

/// The frame of a lens: light comes along z, the object points lie in y.
#[derive(Clone, Copy, Debug)]
pub(in crate::forms::light) struct Axis {
    pub(in crate::forms::light) at: DVec3,
    pub(super) x: DVec3,
    pub(super) y: DVec3,
    pub(in crate::forms::light) z: DVec3,
}

/// An axis of a round face is that of the lens when both agree this well:
/// parts of the size of the face, and radians.
const NEAR: f64 = 0.02;

impl Axis {
    fn new(at: DVec3, z: DVec3) -> Axis {
        // Upright is up in the part when the light does not go that way.
        let up = if z.z.abs() < 0.9 { DVec3::Z } else { DVec3::Y };
        let y = up.reject_from_normalized(z).normalize();
        Axis {
            at,
            x: y.cross(z),
            y,
            z,
        }
    }

    pub(super) fn turned_in(&self, v: DVec3) -> DVec3 {
        DVec3::new(v.dot(self.x), v.dot(self.y), v.dot(self.z))
    }

    pub(super) fn local(&self, p: DVec3) -> DVec3 {
        self.turned_in(p - self.at)
    }

    pub(super) fn world(&self, p: DVec3) -> DVec3 {
        self.at + self.x * p.x + self.y * p.y + self.z * p.z
    }

    /// Of the face the light goes into: through the middle of its rim and
    /// square to it. Where a round face of the same body says it exactly,
    /// that one counts.
    pub(in crate::forms::light) fn of(solid: &Shape, face: usize) -> Result<Axis, AnalysisError> {
        const FLAT: &str = "the face the light goes into has no rim to find an axis from";
        let own = || solid.mesh.tris.iter().filter(|t| t.face as usize == face);
        let out: DVec3 = own()
            .map(|t| (t.p[1] - t.p[0]).cross(t.p[2] - t.p[0]))
            .sum();
        // An edge of one triangle only is on the rim.
        let mut sides: HashMap<[[u64; 3]; 2], (usize, [DVec3; 2])> = HashMap::new();
        for t in own() {
            for k in 0..3 {
                let ends = [t.p[k], t.p[(k + 1) % 3]];
                let mut key = ends.map(|p| p.to_array().map(|v| (v + 0.0).to_bits()));
                key.sort_unstable();
                sides.entry(key).or_insert((0, ends)).0 += 1;
            }
        }
        let (mut middle, mut long, mut far) = (DVec3::ZERO, 0.0, 0.0_f64);
        let rim: Vec<[DVec3; 2]> = (sides.into_values())
            .filter(|(count, _)| *count == 1)
            .map(|(_, ends)| ends)
            .collect();
        for [a, b] in &rim {
            let own = a.distance(*b);
            middle += own * 0.5 * (*a + *b);
            long += own;
        }
        let inwards = (-out).try_normalize().filter(|_| long > 0.0);
        let z = inwards.ok_or_else(|| condition(FLAT))?;
        middle /= long;
        for [a, _] in &rim {
            far = far.max(a.distance(middle));
        }
        for f in 0..solid.solid.faces.len() {
            let Some((at, along)) = axis_of(solid, f) else {
                continue;
            };
            let along = along.normalize_or_zero();
            let along = if along.dot(z) < 0.0 { -along } else { along };
            let foot = at + along * (middle - at).dot(along);
            if along.cross(z).length() < NEAR && foot.distance(middle) < NEAR * far {
                return Ok(Axis::new(foot, along));
            }
        }
        Ok(Axis::new(middle, z))
    }
}

/// Where the axis goes through a face.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Hit {
    pub(super) z: f64,
    pub(super) face: Picked,
    /// Does it leave the body there on its way along z?
    pub(super) leaves: bool,
}

/// All faces a line beside the axis goes through, by rising z. It is `off`
/// from the axis: on it corners of triangles meet.
pub(super) fn hits(bodies: &[BodyOf], axis: &Axis, off: f64) -> Vec<Hit> {
    let (px, py) = (0.61 * off, 0.79 * off);
    let mut out: Vec<Hit> = Vec::new();
    for (b, body) in bodies.iter().enumerate() {
        for t in &body.solid.mesh.tris {
            let [a, b1, c] = t.p.map(|p| axis.local(p));
            // The parts of the corners in the plane square to the axis.
            let side = |p: DVec3, q: DVec3| (q.x - p.x) * (py - p.y) - (q.y - p.y) * (px - p.x);
            let (u, v, w) = (side(b1, c), side(c, a), side(a, b1));
            let all = u + v + w;
            let inside = (u >= 0.0 && v >= 0.0 && w >= 0.0) || (u <= 0.0 && v <= 0.0 && w <= 0.0);
            if !inside || all == 0.0 {
                continue;
            }
            let hit = Hit {
                z: (u * a.z + v * b1.z + w * c.z) / all,
                face: (b, t.face as usize),
                leaves: all > 0.0,
            };
            let same = |h: &&Hit| h.face == hit.face && (h.z - hit.z).abs() < 1e-6;
            if !out.iter().any(|h| same(&h)) {
                out.push(hit);
            }
        }
    }
    out.sort_by(|a, b| a.z.total_cmp(&b.z));
    out
}
