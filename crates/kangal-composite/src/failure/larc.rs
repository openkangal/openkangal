// SPDX-License-Identifier: AGPL-3.0-or-later
//! LaRC03 in plane stress (NASA/TM-2003-212663): cracks between the fibres on
//! the plane where they come first, and fibres that kink where they lie a
//! little askew.
//!
//! The parts of it grow with different powers of the load, so what it answers
//! is an index that is 1 at failure and no more than that: how far a stress is
//! from failing is found by trying factors on it.

use super::{larger, Exposure, Mode};
use crate::error::CompositeError;
use crate::material::PlyMaterial;
use std::sync::OnceLock;

/// The crack of a layer pushed across its fibres, degrees.
const CRACK: f64 = 53.0;
/// Planes that are tried, a degree apart.
const PLANES: usize = 57;
/// Layers together up to this height (mm) are held by their neighbours.
pub(super) const THIN: f64 = 0.7;

/// Sine and cosine of the planes.
fn planes() -> &'static [(f64, f64); PLANES] {
    static ALL: OnceLock<[(f64, f64); PLANES]> = OnceLock::new();
    ALL.get_or_init(|| std::array::from_fn(|n| (n as f64).to_radians().sin_cos()))
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Larc {
    pull1: f64,
    push1: f64,
    pull2: f64,
    push2: f64,
    shear: f64,
    /// The modulus of shear in the layer.
    g12: f64,
    /// The energy of a crack pulled open over that of a sheared one.
    ratio: f64,
    /// Shear strength across the fibres.
    across: f64,
    /// How pressure on the plane holds it: across and along the fibres.
    held: [f64; 2],
    /// How far the fibres lie askew when they kink, radians.
    askew: f64,
}

/// Strain of the matrix per energy and height, pulled and sheared.
fn soft(material: &PlyMaterial) -> [f64; 2] {
    let l = &material.lamina;
    let nu21 = l.nu12 * l.e2 / l.e1;
    [2.0 * (1.0 / l.e2 - nu21 * nu21 / l.e1), 1.0 / l.g12]
}

/// The strengths across the fibres and in shear of a layer `thick` mm high that
/// lies between others: a crack in it cannot open as far.
pub fn held_strengths(material: &PlyMaterial, thick: f64) -> Result<[f64; 2], CompositeError> {
    let lacks = || material.missing("energies of a crack between the fibres");
    let energy = material.toughness.ok_or_else(lacks)?;
    let soft = soft(material);
    let own = |i: usize| (8.0 * energy[i] / (std::f64::consts::PI * thick * soft[i])).sqrt();
    Ok([own(0), own(1)])
}

impl Larc {
    /// `held`: the height of a thin layer between others, when that is to count.
    pub(super) fn new(material: &PlyMaterial, held: Option<f64>) -> Result<Larc, CompositeError> {
        let s = material.strength()?;
        let (mut pull2, mut shear) = (s.pull2, s.shear12);
        if let Some(thick) = held {
            let [pull, sheared] = held_strengths(material, thick)?;
            (pull2, shear) = (pull.max(pull2), sheared.max(shear));
        }
        // Without the energies, those that fit the two strengths.
        let ratio = match material.toughness {
            Some([open, slid]) => open / slid,
            None => {
                let soft = soft(material);
                soft[0] * s.pull2 * s.pull2 / (soft[1] * s.shear12 * s.shear12)
            }
        };
        let crack = CRACK.to_radians();
        let twice = 2.0 * crack;
        let across = s.push2 * crack.cos() * (crack.sin() + crack.cos() / twice.tan());
        // How fibres kink is a matter of the strengths of a thick layer, which
        // the one along the fibres was measured on.
        let along = -s.shear12 * twice.cos() / (s.push2 * crack.cos().powi(2));
        let r = s.shear12 / s.push1;
        let root = 1.0 - 4.0 * (r + along) * r;
        if root < 0.0 || root.is_nan() {
            return Err(CompositeError::Setting(
                "LaRC03: the strengths along the fibres and in shear do not fit each other",
            ));
        }
        let askew = ((1.0 - root.sqrt()) / (2.0 * (r + along))).atan();
        Ok(Larc {
            pull1: s.pull1,
            push1: s.push1,
            pull2,
            push2: s.push2,
            shear,
            g12: material.lamina.g12,
            ratio,
            across,
            held: [-1.0 / twice.tan(), along],
            askew,
        })
    }

    fn pulled(&self, s2: f64, shear: f64) -> f64 {
        let by = s2 / self.pull2;
        (1.0 - self.ratio) * by + self.ratio * by * by + (shear / self.shear).powi(2)
    }

    /// The most exposed plane under pressure across the fibres.
    fn pressed(&self, s2: f64, shear: f64) -> Exposure {
        let [across, along] = self.held;
        let mut worst = (0.0, 0);
        for (degrees, (s, c)) in planes().iter().enumerate() {
            let t = (-s2 * c * (s - across * c)).max(0.0) / self.across;
            let l = (c * (shear.abs() + along * s2 * c)).max(0.0) / self.shear;
            let own = t * t + l * l;
            if own > worst.0 {
                worst = (own, degrees);
            }
        }
        Exposure {
            value: worst.0,
            mode: match worst.1 {
                0 => Mode::BetweenFibresB,
                crack => Mode::BetweenFibresC {
                    crack: crack as f64,
                },
            },
        }
    }

    /// 1 at failure. Below and above it says only on which side.
    pub(super) fn index(&self, [s1, s2, s12]: [f64; 3]) -> Exposure {
        let shear = s12.abs();
        // The stress about the fibres where they kink.
        let turn = (shear + (self.g12 - self.push1) * self.askew) / (self.g12 + s1 - s2);
        let (s, c) = turn.sin_cos();
        let m2 = s * s * s1 + c * c * s2 - 2.0 * s * c * shear;
        let m12 = -s * c * s1 + s * c * s2 + (c * c - s * s) * shear;
        let matrix = if s2 >= 0.0 {
            Exposure {
                value: self.pulled(s2, shear),
                mode: Mode::BetweenFibresA,
            }
        } else if s1 >= -self.push2 {
            self.pressed(s2, shear)
        } else {
            self.pressed(m2, m12)
        };
        let fibre = if s1 >= 0.0 {
            Exposure {
                value: s1 / self.pull1,
                mode: Mode::FibrePull,
            }
        } else {
            let value = match m2 < 0.0 {
                true => (m12.abs() + self.held[1] * m2).max(0.0) / self.shear,
                false => self.pulled(m2, m12),
            };
            Exposure {
                value,
                mode: Mode::FibresKink,
            }
        };
        larger(matrix, fibre)
    }
}
