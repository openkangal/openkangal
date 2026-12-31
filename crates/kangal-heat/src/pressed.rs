// SPDX-License-Identifier: AGPL-3.0-or-later
//! Two flat faces of bare metal pressed on each other: they touch only at the
//! tips of their roughness, and between those lies a gas, a paste or nothing.
//! Touching tips by F. H. Milanez, M. M. Yovanovich and M. B. H. Mantelli (AIAA
//! 2003, eq. 7); the gap by S. Song and M. M. Yovanovich (J. Thermophysics 2,
//! 1988, 43). Design: `docs/design/heat.md`, "Pressed joints".

use crate::curve::Curve;
use crate::hand::erfc;
use std::f64::consts::{PI, SQRT_2};

/// J/(mol·K).
const GAS: f64 = 8.314_462_618;
/// The pressing against the hardness for which the law was measured.
pub(crate) const MEASURED: [f64; 2] = [1e-6, 2.3e-2];

/// Faces pressed on each other the first time.
#[derive(Clone, Debug, PartialEq)]
pub struct Pressed {
    /// On the drawn area, MPa.
    pub pressure: f64,
    /// Of the skin of the softer face, MPa.
    pub hardness: f64,
    /// Of each face: the root mean square of its heights, mm, and the mean
    /// slope of their flanks.
    pub roughness: [f64; 2],
    pub slope: [f64; 2],
    /// What is between the tips; `None`: nothing.
    pub between: Option<Between>,
}

/// What fills the space between two rough faces.
#[derive(Clone, Debug, PartialEq)]
pub struct Between {
    /// mW/(mm·K) over its temperature.
    pub conductivity: Curve,
    /// Of a gas; `None`: a liquid or a paste, which touches the faces.
    pub gas: Option<Molecules>,
}

/// How a gas hands heat to a face.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Molecules {
    /// Pa.
    pub pressure: f64,
    /// kg/mol.
    pub mass: f64,
    /// The part of its heat a molecule hands over at a hit, up to 1.
    pub handed: f64,
    /// Ways it can turn: 2 for nitrogen and air, 0 for helium and argon.
    pub turns: f64,
}

impl Molecules {
    /// Air at the pressure of the sea on machined metal.
    pub const AIR: Molecules = Molecules {
        pressure: 101_325.0,
        mass: 0.028_965,
        handed: 0.80,
        turns: 2.0,
    };

    /// What it can carry when its molecules cross without meeting each other,
    /// mW/(mm²·K), at `t` K.
    fn free(&self, t: f64) -> f64 {
        let speed = (8.0 * GAS * t / (PI * self.mass)).sqrt();
        let handed = self.handed / (2.0 - self.handed);
        1e-3 * 0.5 * self.pressure * speed / t * handed * (1.0 + 0.25 * self.turns)
    }

    fn is_usable(&self) -> bool {
        let above = |v: f64| v > 0.0 && v.is_finite();
        above(self.pressure)
            && above(self.mass)
            && above(self.handed)
            && self.handed <= 1.0
            && self.turns >= 0.0
            && self.turns.is_finite()
    }
}

impl Pressed {
    /// The part of the area that touches.
    pub(crate) fn touching(&self) -> f64 {
        self.pressure / self.hardness
    }

    fn rough(&self) -> f64 {
        self.roughness[0].hypot(self.roughness[1])
    }

    /// How far apart the middles of the two faces stand, mm: heights are spread
    /// as chance does it, and what is hit flows.
    pub(crate) fn apart(&self) -> f64 {
        SQRT_2 * self.rough() * crossing(2.0 * self.touching())
    }

    /// Through the tips, between metals that conduct `k`, mW/(mm²·K).
    pub(crate) fn tips(&self, k: [f64; 2]) -> f64 {
        let both = 2.0 * k[0] * k[1] / (k[0] + k[1]);
        let steep = self.slope[0].hypot(self.slope[1]);
        1.25 * both * steep / self.rough() * self.touching().powf(0.95)
    }

    /// Through what is between, `apart` as [`Pressed::apart`] gives it.
    pub(crate) fn between(&self, apart: f64, t: f64) -> f64 {
        self.between.as_ref().map_or(0.0, |b| {
            let k = b.conductivity.at(t);
            let more = b.gas.map_or(0.0, |g| k / g.free(t));
            k / (apart + more)
        })
    }

    /// Of both together at `t` K between metals that conduct `k`, mW/(mm²·K).
    pub fn conductance(&self, k: [f64; 2], t: f64) -> f64 {
        self.tips(k) + self.between(self.apart(), t)
    }

    pub(crate) fn is_usable(&self) -> bool {
        let sizes = [self.pressure, self.hardness];
        let sizes = sizes.iter().chain(&self.roughness).chain(&self.slope);
        let between = self
            .between
            .as_ref()
            .is_none_or(|b| b.conductivity.least() > 0.0 && b.gas.is_none_or(|g| g.is_usable()));
        between && sizes.copied().all(|v| v > 0.0 && v.is_finite())
    }

    /// Is it pressed as the law was measured?
    pub(crate) fn is_measured(&self) -> bool {
        (MEASURED[0]..=MEASURED[1]).contains(&self.touching())
    }
}

/// Where the complementary error function is `y`, for `y` from 0 to 1.
fn crossing(y: f64) -> f64 {
    let (mut low, mut high) = (0.0, 27.0);
    for _ in 0..80 {
        let middle = 0.5 * (low + high);
        match erfc(middle) > y {
            true => low = middle,
            false => high = middle,
        }
    }
    0.5 * (low + high)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two aluminium faces in nitrogen (methods, wave 2, answer D): tips and
    /// gap, W/(m²·K).
    #[test]
    fn a_joint_conducts_better_when_pressed() {
        let known = [
            (0.1, 3.62, 5.29344, 4.629),
            (1.0, 32.26, 4.41012, 5.493),
            (10.0, 287.49, 3.34022, 7.097),
        ];
        for (pressure, tips, apart, gap) in known {
            let joint = Pressed {
                pressure,
                hardness: 1100.0,
                roughness: [1e-3; 2],
                slope: [0.1; 2],
                between: Some(Between {
                    conductivity: 0.026.into(),
                    gas: Some(Molecules {
                        mass: 0.028,
                        ..Molecules::AIR
                    }),
                }),
            };
            assert!(joint.is_usable() && joint.is_measured());
            let near = |a: f64, b: f64, off: f64| assert!((a - b).abs() < off, "{a} for {b}");
            near(joint.tips([200.0; 2]), tips, 0.005 * tips);
            near(1e3 * joint.apart(), apart, 1e-4);
            near(joint.between(joint.apart(), 300.0), gap, 0.002);
            near(
                joint.conductance([200.0; 2], 300.0),
                tips + gap,
                0.02 * tips,
            );
        }
    }

    #[test]
    fn a_paste_has_no_way_for_molecules() {
        let mut joint = Pressed {
            pressure: 1.0,
            hardness: 1100.0,
            roughness: [1e-3; 2],
            slope: [0.1; 2],
            between: Some(Between {
                conductivity: 1.0.into(),
                gas: None,
            }),
        };
        let own = joint.between(joint.apart(), 300.0);
        assert!((own * joint.apart() - 1.0).abs() < 1e-12);
        joint.pressure = 40.0;
        assert!(!joint.is_measured());
    }
}
