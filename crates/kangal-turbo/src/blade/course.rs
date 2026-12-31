// SPDX-License-Identifier: AGPL-3.0-or-later
//! How the angle of a blade runs from its front to its back: as typed, as the middle line of a
//! section with an even load, or so that the blade takes its load where it is told to
//! (docs/design/bladed-wheel.md, "Shape from loading").

use super::camber::{local, Angles};
use super::meridian::Meridian;
use serde::{Deserialize, Serialize};

/// The middle line of an even load turns without end at both ends. Taken as if it began and
/// ended this part of the blade beyond them it stays smooth.
const BEYOND: f64 = 0.01;

/// Where the load has grown to its full size and where it begins to fall, parts of the way.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Load {
    pub full_from: f64,
    pub full_to: f64,
}

impl Default for Load {
    fn default() -> Load {
        Load {
            full_from: 0.25,
            full_to: 0.6,
        }
    }
}

impl Load {
    /// It is nothing at both edges, else the front is run into and the back carries a load it
    /// cannot hold.
    pub fn is_sound(&self) -> bool {
        self.full_from >= 0.02 && self.full_to <= 0.98 && self.full_from <= self.full_to
    }

    /// The part of the whole load that has been taken at the part `x` of the way.
    pub fn taken(&self, x: f64) -> f64 {
        let (a, b) = (self.full_from, self.full_to);
        let top = 2.0 / (1.0 + b - a);
        let x = x.clamp(0.0, 1.0);
        // The load grows and falls by `6 t⁵ - 15 t⁴ + 10 t³`: a corner in it would come back in
        // the faces of the blade.
        let grown = |t: f64| t.powi(4) * (t * t - 3.0 * t + 2.5);
        if x < a {
            top * a * grown(x / a)
        } else if x < b {
            top * (0.5 * a + x - a)
        } else {
            1.0 - top * (1.0 - b) * grown((1.0 - x) / (1.0 - b))
        }
    }
}

/// The edge at which the fluid has no whirl as seen from outside: this gives the speed of the
/// wheel over that of the fluid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Still {
    Front,
    Back,
    /// The blades themselves stand.
    Blades,
}

/// How the wheel tells the course of its angles.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Middle {
    /// From one angle to the other, early or late by the turning.
    #[default]
    Angles,
    /// The middle line of a section with an even load.
    EvenLoad,
    /// From the load at the hub and at the tip.
    Loaded { hub: Load, tip: Load },
}

/// The course along one line.
#[derive(Clone, Debug)]
pub enum Course {
    Turning(f64),
    EvenLoad,
    Loaded(Box<Loaded>),
}

/// The load along a line at the part `s` of the height.
#[derive(Clone, Debug)]
pub struct Loaded {
    pub load: Load,
    pub still: Still,
    pub hub: (Meridian, [f64; 2]),
    pub casing: (Meridian, [f64; 2]),
    pub s: f64,
}

impl Loaded {
    /// Radius of the line, and the speed along it over that at the front: what passes is the
    /// same everywhere. The fluid is taken as of one density.
    fn place(&self, m: f64) -> [f64; 2] {
        let open = |m: f64| {
            let (a, b) = (local(&self.hub, m)[0], local(&self.casing, m)[0]);
            let radius = a.x + (b.x - a.x) * self.s;
            (radius, a.distance(b) * 0.5 * (a.x + b.x))
        };
        let (radius, now) = open(m);
        [radius, open(0.0).1 / now]
    }

    fn at(&self, ends: Angles, m: f64) -> f64 {
        // All speeds over that along the line at the front.
        let ([r1, v1], [r2, v2]) = (self.place(0.0), self.place(1.0));
        let (seen1, seen2) = (v1 * ends.inlet.tan(), v2 * ends.outlet.tan());
        let turning = match self.still {
            Still::Front => -seen1 / r1,
            Still::Back => -seen2 / r2,
            Still::Blades => 0.0,
        };
        let whirl = |r: f64, seen: f64| r * (turning * r + seen);
        let (k1, k2) = (whirl(r1, seen1), whirl(r2, seen2));
        let k = k1 + (k2 - k1) * self.load.taken(m);
        let [r, v] = self.place(m);
        ((k / r - turning * r) / v).atan()
    }
}

impl Course {
    /// The angle at `way` along a blade with these angles at its ends.
    pub fn angle(&self, ends: Angles, way: f64) -> f64 {
        match self {
            Course::Turning(early) => {
                let way = way + early * way * (1.0 - way);
                ends.inlet + (ends.outlet - ends.inlet) * way
            }
            Course::EvenLoad => {
                let middle = 0.5 * (ends.inlet + ends.outlet);
                let turned = ends.inlet - ends.outlet;
                // The circular arc through the same height turns by `4 atan(2 y(½))`.
                let high = 0.5 * (0.25 * turned).tan();
                let sum = |u: f64| u * u.ln() - u;
                let whole = sum(1.0 + BEYOND) + sum(BEYOND) - 2.0 * sum(0.5 + BEYOND);
                let slope = high / whole * ((1.0 + BEYOND - way) / (BEYOND + way)).ln();
                middle + slope.atan()
            }
            Course::Loaded(l) => l.at(ends, way),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blade::camber::{Camber, CamberSpec};
    use crate::blade::{Fibre, Stacking};
    use glam::DVec2;

    /// 15 blades at 150 mm, 50 mm long: whirl times radius from 0 to 10.5 m²/s at 1000 rad/s
    /// and 120 m/s wraps the blade by 17.9138 degrees (17.9521 if the load grew and fell evenly).
    #[test]
    fn a_loaded_blade_wraps_as_its_whirl_asks() {
        let line = |r: f64| {
            let l = Meridian::line(DVec2::new(r, 50.0), DVec2::new(r, 0.0));
            (l, [0.0, 1.0])
        };
        let (hub, casing) = (line(130.0), line(170.0));
        let ends = Angles {
            inlet: -(1000.0 * 0.15 / 120.0f64).atan(),
            outlet: -((1000.0 * 0.15 - 10.5 / 0.15) / 120.0f64).atan(),
        };
        assert!((ends.inlet.to_degrees() + 51.3402).abs() < 1e-4);
        assert!((ends.outlet.to_degrees() + 33.6901).abs() < 1e-4);
        let course = Course::Loaded(Box::new(Loaded {
            load: Load::default(),
            still: Still::Front,
            hub: hub.clone(),
            casing: casing.clone(),
            s: 0.5,
        }));
        for (way, want) in [(0.0, ends.inlet), (1.0, ends.outlet)] {
            assert!((course.angle(ends, way) - want).abs() < 1e-12);
        }
        let camber = Camber::new(CamberSpec {
            hub,
            casing,
            angles: [ends; 3],
            courses: [course.clone(), course.clone(), course],
            changes: [None, None, None],
            fibre: Fibre::Free,
            stacking: Stacking { at: 0.0, lean: 0.0 },
        });
        let wrap = camber.wrap()[1].to_degrees();
        assert!((wrap.abs() / 17.913_773 - 1.0).abs() < 1e-6, "{wrap}");
    }

    #[test]
    fn all_of_a_load_is_taken() {
        let own = Load::default();
        assert_eq!((own.taken(0.0), own.taken(1.0)), (0.0, 1.0));
        for x in [own.full_from, own.full_to] {
            assert!((own.taken(x - 1e-9) - own.taken(x + 1e-9)).abs() < 1e-8);
        }
        // Its slope is 2 / (1 + b - a) in the middle.
        let slope = (own.taken(0.5) - own.taken(0.4)) / 0.1;
        assert!((slope - 2.0 / 1.35).abs() < 1e-12);
    }

    /// Lift coefficient 1: 5.51589 % high in the middle, a slope of 0.174850 at 10 %, and the
    /// turning of an arc of 25.1812 degrees.
    #[test]
    fn the_even_load_has_its_middle_line() {
        let turned = 25.1812f64.to_radians();
        let ends = Angles {
            inlet: 0.5 * turned,
            outlet: -0.5 * turned,
        };
        let slope = Course::EvenLoad.angle(ends, 0.1).tan();
        assert!((slope / 0.174_850 - 1.0).abs() < 0.05, "{slope}");
        assert!(Course::EvenLoad.angle(ends, 0.5).abs() < 1e-12);
        let steps = 20_000;
        let high: f64 = (0..steps / 2)
            .map(|k| {
                let way = (k as f64 + 0.5) / steps as f64;
                Course::EvenLoad.angle(ends, way).tan()
            })
            .sum::<f64>()
            / steps as f64;
        assert!((high / 0.055_158_9 - 1.0).abs() < 1e-5, "{high}");
    }
}
