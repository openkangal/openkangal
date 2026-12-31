// SPDX-License-Identifier: AGPL-3.0-or-later
//! A copy that comes out right: larger by what the material shrinks, and its
//! outlines moved in the plane of the layers by what the printer lays too
//! much or too little. The part itself stays.

use super::Tri3;
use glam::{DMat2, DVec2, DVec3};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sizes {
    /// By how much of its size it shrinks along x, y and z, 0 to 1.
    pub shrink: DVec3,
    /// How far outlines move into the material, mm: holes grow and outer
    /// sizes lessen by it on each side.
    pub inwards: f64,
}

impl Sizes {
    pub fn is_none(&self) -> bool {
        *self == Sizes::default()
    }

    /// What every length is multiplied by.
    pub fn factor(&self) -> DVec3 {
        (DVec3::ONE - self.shrink).recip()
    }
}

/// Faces that look up or down more than this have no outline in a layer
/// (length of the level part of the normal).
const LEVEL: f64 = 0.05;

/// `tris` in the sizes they are printed in. `None`: `sizes` makes no sense.
pub fn resized(tris: &[Tri3], sizes: &Sizes) -> Option<Vec<Tri3>> {
    let sound = |s: f64| s.is_finite() && (-0.5..0.5).contains(&s);
    if !(sizes.shrink.to_array().into_iter().all(sound) && sizes.inwards.is_finite()) {
        return None;
    }
    let factor = sizes.factor();
    let mut out: Vec<Tri3> = tris.iter().map(|t| t.map(|p| p * factor)).collect();
    if sizes.inwards == 0.0 {
        return Some(out);
    }
    // Each corner goes where the outlines of all faces round it have moved:
    // one side in and up to two directions in a layer.
    let key = |p: DVec3| p.to_array().map(|v| (v * 1e5).round() as i64);
    let mut round: HashMap<[i64; 3], Vec<DVec2>> = HashMap::new();
    for t in &out {
        let normal = (t[1] - t[0]).cross(t[2] - t[0]).normalize_or_zero();
        let level = normal.truncate();
        if level.length() < LEVEL {
            continue;
        }
        let level = level.normalize();
        for p in t {
            let own = round.entry(key(*p)).or_default();
            if own.iter().all(|n| n.dot(level) < 1.0 - 1e-6) {
                own.push(level);
            }
        }
    }
    let moves: HashMap<[i64; 3], DVec2> = (round.into_iter())
        .map(|(at, normals)| (at, corner(&normals) * -sizes.inwards))
        .collect();
    for p in out.iter_mut().flatten() {
        if let Some(by) = moves.get(&key(*p)) {
            *p += by.extend(0.0);
        }
    }
    Some(out)
}

/// The step that takes a corner 1 along each of the `normals` round it, as
/// well as one step can.
fn corner(normals: &[DVec2]) -> DVec2 {
    let mut m = DMat2::ZERO;
    let mut b = DVec2::ZERO;
    for n in normals {
        m += DMat2::from_cols(*n * n.x, *n * n.y);
        b += *n;
    }
    let mean = b.normalize_or_zero();
    // Nearly one direction: straight along it.
    if m.determinant() < 1e-3 * normals.len() as f64 {
        return mean;
    }
    let step = m.inverse() * b;
    // A very sharp corner does not run away.
    step.clamp_length_max(4.0)
}
