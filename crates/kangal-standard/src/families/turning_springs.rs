// SPDX-License-Identifier: AGPL-3.0-or-later
//! Springs to turn, wound close from round wire, with two straight legs.
//! Rate, legs and closing follow from the bending of the wire
//! (docs/design/standard-parts.md section 9).

use super::springs::{coiled, COILS, MEAN, WIRE};
use crate::family::{About, Choice, Family, Group, Input, Refusal, Source};
use crate::material::STEEL;
use crate::part::{Data, Dimension, Seat};
use crate::shape::{bent, curve, Shape};
use glam::DVec3;
use kangal_kernel::rib::PathSeg;
use std::f64::consts::{PI, TAU};

const fn leg(key: &'static str, name: &'static str) -> Input {
    Input {
        key,
        name,
        length: true,
        usual: 30.0,
    }
}

const FIRST: Input = leg("first_leg", "Length of the first leg");
const SECOND: Input = leg("second_leg", "Length of the second leg");
const MOMENT: Input = Input {
    key: "moment",
    name: "Moment to look at, N mm",
    length: false,
    usual: 1000.0,
};

/// Young's modulus of patented wire, MPa.
const YOUNG: f64 = 206_000.0;
/// As in the springs to pull.
const AIR: f64 = 1.01;
const PER_TURN: f64 = 48.0;

pub static TORSION: Torsion = Torsion {
    about: About {
        id: "torsion_spring",
        name: "Torsion spring",
        standard: "",
        group: Group::Springs,
        words: &["coil", "helical", "turning", "leg"],
        source: Source {
            compared: &["computed; Young's modulus from general knowledge"],
            to_check: &["k"],
        },
    },
};

pub struct Torsion {
    about: About,
}

struct Spring {
    wire: f64,
    mean: f64,
    coils: f64,
    legs: [f64; 2],
    moment: f64,
}

impl Spring {
    fn of(choice: &Choice) -> Result<Spring, Refusal> {
        let [wire, mean, coils] = coiled(choice)?;
        let legs = [&FIRST, &SECOND].map(|i| choice.value(i));
        let moment = choice.value(&MOMENT);
        if !legs.iter().all(|l| *l >= wire) {
            return Err(Refusal::Value(
                "The legs must be at least as long as the wire is thick",
            ));
        }
        if moment <= 0.0 {
            return Err(Refusal::Value("The moment must be above zero"));
        }
        let spring = Spring {
            wire,
            mean,
            coils,
            legs,
            moment,
        };
        Ok(spring)
    }

    /// The coils that turn: a straight leg bends as a third of its length on
    /// the coils would.
    fn active(&self) -> f64 {
        self.coils + self.legs.iter().sum::<f64>() / (3.0 * PI * self.mean)
    }

    /// N mm a radian.
    fn rate(&self) -> f64 {
        YOUNG * self.wire.powi(4) / (64.0 * self.mean * self.active())
    }

    /// Turned by the moment, radians.
    fn turned(&self) -> f64 {
        self.moment / self.rate()
    }

    /// At the inside of the coils, MPa.
    fn stress(&self) -> f64 {
        let c = self.mean / self.wire;
        let more = (4.0 * c * c - c - 1.0) / (4.0 * c * (c - 1.0));
        more * 32.0 * self.moment / (PI * self.wire.powi(3))
    }

    /// Inside of the coils when it is turned: they close.
    fn inside(&self) -> f64 {
        self.mean * self.coils / (self.coils + self.turned() / TAU) - self.wire
    }
}

impl Family for Torsion {
    fn about(&self) -> &About {
        &self.about
    }

    fn sizes(&self) -> Vec<&'static str> {
        Vec::new()
    }

    fn inputs(&self, _size: &str) -> Vec<Input> {
        vec![WIRE, MEAN, COILS, FIRST, SECOND, MOMENT]
    }

    fn data(&self, choice: &Choice) -> Result<Data, Refusal> {
        let s = Spring::of(choice)?;
        let name = format!(
            "{} - {} x {}, {} coils, legs {} and {}",
            self.about.name, s.wire, s.mean, s.coils, s.legs[0], s.legs[1]
        );
        let mut data = Data::new(name, STEEL, Seat::on(s.mean - s.wire));
        data.dimensions = vec![
            Dimension::new("d", "Diameter of the wire", s.wire),
            Dimension::new("D", "Middle diameter of the coils", s.mean),
            Dimension::other("n", "Coils", s.coils, "-"),
            Dimension::other("na", "Coils with the part of the legs", s.active(), "-"),
            Dimension::new("Lk", "Length of the coils", (s.coils + 1.0) * s.wire),
            Dimension::new("l1", "Length of the first leg", s.legs[0]),
            Dimension::new("l2", "Length of the second leg", s.legs[1]),
            Dimension::other("k", "Rate", s.rate(), "N mm/rad"),
            Dimension::other(
                "a",
                "Turned by the moment",
                s.turned().to_degrees(),
                "\u{b0}",
            ),
            Dimension::other("s", "Stress by the moment", s.stress(), "MPa"),
        ];
        // Turned so far, the coils close on any pin.
        let inside = s.inside();
        if inside > 0.0 {
            let name = "Inside of the coils then: the pin must be thinner";
            data.dimensions.push(Dimension::new("Di", name, inside));
        }
        Ok(data)
    }

    /// Right-handed; the legs go on straight where the coils end.
    fn shape(&self, choice: &Choice) -> Result<Shape, Refusal> {
        let s = Spring::of(choice)?;
        let (r, rise) = (0.5 * s.mean, AIR * s.wire / TAU);
        let at = |a: f64| DVec3::new(r * a.cos(), r * a.sin(), rise * a + 0.5 * s.wire);
        let on = |a: f64| DVec3::new(-r * a.sin(), r * a.cos(), rise).normalize();
        let end = TAU * s.coils;
        let n = ((s.coils * PER_TURN).ceil() as usize).max(8);
        let points: Vec<DVec3> = (0..=n).map(|k| at(end * k as f64 / n as f64)).collect();
        let start = at(0.0) - s.legs[0] * on(0.0);
        let segs = vec![
            PathSeg::Line {
                a: start,
                b: at(0.0),
            },
            curve(&points, [on(0.0), on(end)])?,
            PathSeg::Line {
                a: at(end),
                b: at(end) + s.legs[1] * on(end),
            },
        ];
        let body = bent(0, segs, (start, on(0.0)), s.wire)?;
        Ok(Shape::new(body, Vec::new()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Wire 2, coils 16, 6 of them: by hand.
    #[test]
    fn rate_angle_and_stress_are_those_worked_out_by_hand() {
        let spring = |legs| Spring {
            wire: 2.0,
            mean: 16.0,
            coils: 6.0,
            legs,
            moment: 1000.0,
        };
        let s = spring([0.0; 2]);
        assert!((s.rate() - 536.458_3).abs() < 1e-4);
        assert!((s.turned().to_degrees() - 106.803_8).abs() < 1e-4);
        assert!((s.stress() - 1403.974).abs() < 1e-3);
        assert!((s.inside() - 13.246_14).abs() < 1e-5);
        assert!((spring([30.0, 40.0]).active() - 6.464_20).abs() < 1e-5);
    }
}
