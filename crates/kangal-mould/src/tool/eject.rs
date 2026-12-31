// SPDX-License-Identifier: AGPL-3.0-or-later
//! What holds a thin sleeve that shrank on its round core, and the pins that
//! push it off.

use super::above_zero;
use std::f64::consts::PI;

/// mm, MPa, rad.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sleeve {
    /// Of the core.
    pub radius: f64,
    pub length: f64,
    pub wall: f64,
    /// How much shorter it would be if the core let it, as a share.
    pub shrink: f64,
    /// Of the plastic at the temperature the mould opens at.
    pub stiffness: f64,
    /// `Some`: a closed end or a long core holds its length too; the sideways
    /// share of the plastic.
    pub held_along: Option<f64>,
    pub friction: f64,
    pub draft: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pushed {
    /// On the core, MPa.
    pub pressure: f64,
    /// N; 0 or less: it falls off by itself.
    pub force: f64,
    /// The draft from which it does, rad.
    pub free_from: f64,
}

impl Sleeve {
    pub fn pushed(&self) -> Option<Pushed> {
        let sizes = [self.radius, self.length, self.wall, self.stiffness];
        let side = self.held_along.unwrap_or(0.0);
        let sound = above_zero(&sizes)
            && (0.0..1.0).contains(&self.shrink)
            && self.friction >= 0.0
            && self.friction.is_finite()
            && (0.0..0.5).contains(&side)
            && (0.0..PI / 2.0).contains(&self.draft)
            // Thin: the stress is even through the wall.
            && self.wall <= 0.2 * self.radius;
        if !sound {
            return None;
        }
        let pressure = self.stiffness * self.shrink * self.wall / self.radius / (1.0 - side);
        let (sin, cos) = self.draft.sin_cos();
        let skin = 2.0 * PI * self.radius * self.length;
        Some(Pushed {
            pressure,
            force: pressure * skin * (self.friction * cos - sin),
            free_from: self.friction.atan(),
        })
    }
}

/// Round pins of steel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pins {
    pub count: usize,
    pub diameter: f64,
    /// Free to bend aside, mm.
    pub free: f64,
    pub stiffness: f64,
}

impl Pins {
    /// On the plastic under each, MPa.
    pub fn under(&self, force: f64) -> Option<f64> {
        let sound = self.count > 0 && above_zero(&[self.diameter]) && force.is_finite();
        let area = PI * self.diameter * self.diameter / 4.0;
        sound.then(|| force.max(0.0) / (self.count as f64 * area))
    }

    /// The force one bends aside at, both ends held in place only, N.
    pub fn buckles_at(&self) -> Option<f64> {
        let second = PI * self.diameter.powi(4) / 64.0;
        above_zero(&[self.diameter, self.free, self.stiffness])
            .then(|| PI * PI * self.stiffness * second / (self.free * self.free))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SLEEVE: Sleeve = Sleeve {
        radius: 20.0,
        length: 40.0,
        wall: 2.0,
        shrink: 0.006,
        stiffness: 1500.0,
        held_along: None,
        friction: 0.3,
        draft: 0.0,
    };

    #[test]
    fn a_sleeve_holds_on_its_core() {
        let straight = SLEEVE.pushed().unwrap();
        assert!((straight.pressure - 0.9).abs() < 1e-12);
        assert!((straight.force - 1357.168).abs() < 1e-3);
        assert!((straight.free_from.to_degrees() - 16.699).abs() < 1e-3);
        let leaning = |degrees: f64| Sleeve {
            draft: degrees.to_radians(),
            ..SLEEVE
        };
        let one = leaning(1.0).pushed().unwrap();
        assert!((one.force - 1278.008).abs() < 1e-3);
        assert!(leaning(17.0).pushed().unwrap().force < 0.0);
        let closed = Sleeve {
            held_along: Some(0.4),
            ..SLEEVE
        };
        assert!((closed.pushed().unwrap().pressure - 1.5).abs() < 1e-12);
        let thick = Sleeve {
            wall: 5.0,
            ..SLEEVE
        };
        assert_eq!(thick.pushed(), None);
    }

    #[test]
    fn pins_press_and_bend_aside() {
        let pins = Pins {
            count: 4,
            diameter: 5.0,
            free: 200.0,
            stiffness: 210_000.0,
        };
        assert!((pins.under(1278.008).unwrap() - 16.272).abs() < 1e-3);
        assert!((pins.buckles_at().unwrap() - 1589.7).abs() < 0.1);
        assert_eq!(pins.under(-5.0), Some(0.0));
        assert_eq!(Pins { count: 0, ..pins }.under(1.0), None);
    }
}
