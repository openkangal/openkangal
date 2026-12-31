// SPDX-License-Identifier: AGPL-3.0-or-later
//! Liquid that is together takes the room it has to.
//!
//! The density follows from how the parcels go towards each other. Two free
//! surfaces that meet are pressed before they touch, as each already has the
//! full density: they stay apart, and what is poured in fills a third more
//! than its volume, under too high a pressure. (That such methods gain volume
//! in splashing flows is known: C. Pilloton et al., Comput. Methods Appl. Mech.
//! Eng. (2024); the cure here is our own.) So the room really taken is summed up too. Where
//! gaps are left inside the liquid, its pressure gives way until the weight of
//! what lies above has closed them. It never pulls: spray and thin films are
//! left as they are.

use super::kernel::Kernel;
use super::near::Side;
use super::rates::Rules;
use glam::DVec3;

/// Gaps up to this part are the disorder of any liquid.
const DISORDER: f64 = 0.02;
/// How fast the pressure gives way, by the time sound needs over the
/// smoothing length and by the part that is missing.
const EASE: f64 = 4.0;

/// How much of the surroundings of a parcel is filled.
pub(super) struct Filled {
    /// m³ of a parcel.
    volume: f64,
    part: f64,
    /// Towards where more is, 1/m.
    towards: DVec3,
}

impl Filled {
    pub fn by_itself(r: &Rules) -> Filled {
        let volume = r.mass / r.density;
        Filled {
            volume,
            part: volume * r.kernel.value(0.0),
            towards: DVec3::ZERO,
        }
    }

    /// Another parcel, with the value and the slope of the kernel there.
    pub fn add(&mut self, value: f64, slope: DVec3) {
        self.part += self.volume * value;
        self.towards += slope * self.volume;
    }

    pub fn add_wall(&mut self, side: &Side, kernel: &Kernel) {
        self.part += kernel.beyond(side.distance);
        self.towards -= side.normal * kernel.plane(side.distance);
    }

    /// The part that is missing without a free surface being there.
    fn gaps(&self, kernel: &Kernel) -> f64 {
        let surface = kernel.missing(self.towards.length());
        (1.0 - surface - self.part - DISORDER).max(0.0)
    }

    /// kg/m³s that go from a parcel of `density`.
    pub fn eased(&self, r: &Rules, density: f64) -> f64 {
        let pressed = (density - r.density).max(0.0);
        EASE * r.sound / r.kernel.h * self.gaps(&r.kernel) * pressed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is missing in water from -8 to `top` layers, seen from the origin,
    /// with parcels `apart` spacings from each other.
    fn gaps(top: i32, apart: f64) -> f64 {
        let kernel = Kernel::new(1.3);
        let mut own = Filled {
            volume: 1.0,
            part: kernel.value(0.0),
            towards: DVec3::ZERO,
        };
        for k in -8..=top {
            for j in -8..=8 {
                for i in -8..=8 {
                    let away = -DVec3::new(i.into(), j.into(), k.into()) * apart;
                    let far = away.length();
                    if far > 0.0 {
                        own.add(kernel.value(far), away * kernel.slope(far));
                    }
                }
            }
        }
        own.gaps(&kernel)
    }

    #[test]
    fn gaps_are_told_from_a_free_surface() {
        for top in 0..5 {
            assert_eq!(gaps(top, 1.0), 0.0, "{top}");
            assert_eq!(gaps(top, 0.99), 0.0, "{top}");
        }
        // A third more room than it needs: a quarter is missing.
        assert!((gaps(5, 1.1) - 0.2).abs() < 0.02);
        assert!(gaps(0, 1.1) > 0.05);
    }
}
