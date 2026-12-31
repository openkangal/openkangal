// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cloth that is sheared when it is laid (docs/design/composites.md, "Sheared
//! cloth").
//!
//! Threads that no longer cross at a right angle carry otherwise: the cloth is
//! two plies with fibres one way, half of it each, along its warp and along its
//! weft. The two together are even about the line half way between the threads,
//! so the layer stays one with two axes, turned to that line.

use crate::material::{Lamina, PlyMaterial};
use crate::matrix::{times, Matrix3};
use crate::turn::{stiffness_to_laminate, strain_to_layer};

/// A shear below this (degrees) changes nothing.
const NONE: f64 = 1e-6;
/// Warp and weft whose stiffness differs by more than this share are not even
/// about the line between them.
const EVEN: f64 = 0.1;
/// Stiffness across the fibres over the shear modulus in the layer, of fibres
/// one way in resin: between 1.5 and 3 for carbon and glass (an estimate).
const ACROSS: f64 = 2.0;

/// The threads of a sheared layer: what the cloth was before.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Threads {
    /// The angle from warp to weft less a right angle, radians.
    shear: f64,
    woven: Lamina,
}

/// A ply with fibres one way of which the cloth is made half and half. Its
/// stiffness across the fibres is an estimate; whatever it is, warp and weft at
/// a right angle give the cloth back.
pub fn half_ply(cloth: &Lamina) -> Option<Lamina> {
    let q = cloth.stiffness();
    let (one, other, mixed) = (q[0][0], q[1][1], q[0][1]);
    if (one - other).abs() > EVEN * one.max(other) {
        return None;
    }
    let both = one + other;
    // Wide enough for the contraction, and not over half of the cloth.
    let across = (ACROSS * cloth.g12).max(2.0 * mixed).min(0.5 * both);
    let along = both - across;
    let by = 1.0 - mixed * mixed / (along * across);
    (by > 0.0).then_some(Lamina {
        e1: along * by,
        e2: across * by,
        nu12: mixed / across,
        ..*cloth
    })
}

/// Two halves of `half` with this shear (radians) between their directions, in
/// the axes half way between them: the first axis lies half of a right angle
/// and half of the shear from the first direction.
pub fn crossed(half: &Lamina, shear: f64) -> Lamina {
    let by = 0.5 * (std::f64::consts::FRAC_PI_2 + shear);
    let own = half.stiffness();
    let turned = [by, -by].map(|a| stiffness_to_laminate(&own, a));
    let q: Matrix3 =
        std::array::from_fn(|i| std::array::from_fn(|j| 0.5 * (turned[0][i][j] + turned[1][i][j])));
    let rest = 1.0 - q[0][1] * q[0][1] / (q[0][0] * q[1][1]);
    let through = 0.5 * (half.g13 + half.g23);
    let even = |v: [f64; 2]| [0.5 * (v[0] + v[1]); 2];
    Lamina {
        e1: q[0][0] * rest,
        e2: q[1][1] * rest,
        nu12: q[0][1] / q[1][1],
        g12: q[2][2],
        g13: through,
        g23: through,
        // Of the cloth as it was woven: how the threads work like scissors when
        // they warm is not in it.
        heat: even(half.heat),
        moisture: even(half.moisture),
        shrink: even(half.shrink),
    }
}

/// `material` sheared by degrees, and its threads. `None`: it stays as it is,
/// as it is no cloth, is not sheared, or its warp and weft are too different.
pub(crate) fn sheared(material: &PlyMaterial, degrees: f64) -> Option<(Lamina, Threads)> {
    if !material.is_sheared_by(degrees) {
        return None;
    }
    let half = half_ply(&material.lamina)?;
    let threads = Threads {
        shear: degrees.to_radians(),
        woven: material.lamina,
    };
    Some((crossed(&half, threads.shear), threads))
}

impl PlyMaterial {
    fn is_sheared_by(&self, degrees: f64) -> bool {
        self.kind == crate::Kind::Fabric && degrees.abs() > NONE
    }

    /// A cloth sheared by degrees whose stiffness is still taken as woven: its
    /// warp and weft are too different for the way it is found.
    pub fn stays_woven(&self, degrees: f64) -> bool {
        self.is_sheared_by(degrees) && half_ply(&self.lamina).is_none()
    }
}

impl Threads {
    /// From the warp to the first axis of the layer, radians.
    pub(crate) fn axis(&self) -> f64 {
        0.5 * (std::f64::consts::FRAC_PI_2 + self.shear)
    }

    /// The stresses of the cloth as it was tested, warp, weft and shear, when
    /// its threads are stretched and turned as they are under `strain` in the
    /// axes of the sheared layer. The strengths of the cloth hold for them.
    pub(crate) fn stress(&self, strain: [f64; 3]) -> [f64; 3] {
        let by = self.axis();
        let along = |angle: f64| strain_to_layer(strain, angle)[0];
        let (warp, weft) = (along(-by), along(by));
        let (s, c) = by.sin_cos();
        let both = c * c * strain[0] - s * s * strain[1];
        // By how much the angle between them gets smaller.
        let (sin, cos) = (2.0 * by).sin_cos();
        let closed = (2.0 * both - cos * (warp + weft)) / sin;
        times(&self.woven.stiffness(), &[warp, weft, closed])
    }

    /// Shear stresses through the layer `13 23` along warp and weft.
    pub(crate) fn through(&self, shear: [f64; 2]) -> [f64; 2] {
        let (s, c) = self.axis().sin_cos();
        let warp = c * shear[0] - s * shear[1];
        // Across the warp, on the side of the weft.
        [warp, s * shear[0] + c * shear[1]]
    }
}
