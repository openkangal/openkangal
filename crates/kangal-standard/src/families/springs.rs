// SPDX-License-Identifier: AGPL-3.0-or-later
//! Compression springs of round wire (DIN 2098 shape, reckoned by the
//! formulas of EN 13906-1), free in all their dimensions.

use super::lengths;
use crate::family::{About, Choice, Family, Group, Input, Lengths, Refusal, Source};
use crate::material::STEEL;
use crate::part::{Data, Dimension, Rating, Seat};
use crate::shape::{circle, swept_along, Shape};
use glam::DVec2;

pub(super) const WIRE: Input = Input {
    key: "wire",
    name: "Diameter of the wire",
    length: true,
    usual: 2.0,
};
pub(super) const MEAN: Input = Input {
    key: "mean",
    name: "Middle diameter of the coils",
    length: true,
    usual: 16.0,
};
pub(super) const COILS: Input = Input {
    key: "coils",
    name: "Active coils",
    length: false,
    usual: 6.0,
};

/// Shear modulus of patented wire, MPa.
pub(super) const SHEAR: f64 = 81_500.0;
/// How much more than its thickness a closed coil rises.
const CLOSED: f64 = 1.03;

pub static COMPRESSION: Compression = Compression {
    about: About {
        id: "compression_spring",
        name: "Compression spring",
        standard: "EN 13906-1",
        group: Group::Springs,
        words: &["coil", "helical", "din 2098"],
        source: Source {
            compared: &["computed; the shear modulus from general knowledge"],
            to_check: &["R"],
        },
    },
};

pub struct Compression {
    about: About,
}

/// Wire, middle diameter and coils of any spring that can be wound.
pub(super) fn coiled(choice: &Choice) -> Result<[f64; 3], Refusal> {
    let [wire, mean, coils] = [&WIRE, &MEAN, &COILS].map(|i| choice.value(i));
    let refuse = |why| Err(Refusal::Value(why));
    if wire <= 0.0 || mean < 3.0 * wire || mean > 25.0 * wire {
        return refuse("The coils must be 3 to 25 times as wide as the wire");
    }
    if !(1.0..=100.0).contains(&coils) {
        return refuse("There must be 1 to 100 active coils");
    }
    Ok([wire, mean, coils])
}

/// A spring that can be wound.
struct Spring {
    wire: f64,
    mean: f64,
    coils: f64,
    length: f64,
}

impl Spring {
    fn of(choice: &Choice) -> Result<Spring, Refusal> {
        let [wire, mean, coils] = coiled(choice)?;
        Ok(Spring {
            wire,
            mean,
            coils,
            length: choice.length.unwrap_or_default(),
        })
    }

    /// The free lengths it can be wound to: from the coils all but touching
    /// to those that rise by their diameter in a turn, where the formulas of
    /// the rate end. In tenths of a millimetre, inwards.
    fn range(&self) -> [f64; 2] {
        let long = |pitch: f64| self.wire * (1.0 + 2.0 * CLOSED) + self.coils * pitch;
        [
            (10.0 * long(CLOSED * self.wire)).ceil() / 10.0,
            (10.0 * long(self.mean)).floor() / 10.0,
        ]
    }

    /// Rise of an active coil. One closed coil is at each end.
    fn pitch(&self) -> f64 {
        (self.length - self.wire * (1.0 + 2.0 * CLOSED)) / self.coils
    }

    /// Length with all coils touching.
    fn solid_length(&self) -> f64 {
        (self.coils + 3.0) * self.wire
    }

    /// N/mm.
    fn rate(&self) -> f64 {
        SHEAR * self.wire.powi(4) / (8.0 * self.mean.powi(3) * self.coils)
    }

    /// Height of the wire's middle after `t` turns; the slope changes over
    /// the first and the last half turn of the active coils.
    fn rise(&self, t: f64) -> f64 {
        let closed = CLOSED * self.wire;
        // The steep part starts at `a` and ends at `b`; both changes lose
        // as much height as a sharp bend in their middle.
        let (a, b, soft) = (1.0, 1.0 + self.coils, 0.5);
        let ramp = |x: f64| {
            // The integral of a step smoothed from -soft/2 to soft/2.
            let u = (x / soft + 0.5).clamp(0.0, 1.0);
            let inside = soft * (u.powi(3) - 0.5 * u.powi(4));
            inside + (x - 0.5 * soft).max(0.0)
        };
        let steep = self.pitch() - closed;
        0.5 * self.wire + closed * t + steep * (ramp(t - a) - ramp(t - b))
    }
}

impl Family for Compression {
    fn about(&self) -> &About {
        &self.about
    }

    fn sizes(&self) -> Vec<&'static str> {
        Vec::new()
    }

    fn lengths(&self, choice: &Choice) -> Option<Lengths> {
        let spring = Spring::of(choice).ok()?;
        Some(lengths::of_spring(spring.range()))
    }

    fn length_name(&self) -> &'static str {
        "Free length"
    }

    fn inputs(&self, _size: &str) -> Vec<Input> {
        vec![WIRE, MEAN, COILS]
    }

    fn data(&self, choice: &Choice) -> Result<Data, Refusal> {
        let s = Spring::of(choice)?;
        let name = format!(
            "{} {} - {} x {} x {}, {} active coils",
            self.about.name, self.about.standard, s.wire, s.mean, s.length, s.coils
        );
        let mut data = Data::new(name, STEEL, Seat::on(s.mean - s.wire));
        data.dimensions = vec![
            Dimension::new("d", "Diameter of the wire", s.wire),
            Dimension::new("D", "Middle diameter of the coils", s.mean),
            Dimension::other("n", "Active coils", s.coils, "-"),
            Dimension::new("L0", "Free length", s.length),
            Dimension::new("Lc", "Length with the coils touching", s.solid_length()),
            Dimension::other("R", "Rate", s.rate(), "N/mm"),
        ];
        data.ratings = vec![Rating {
            name: "Force with the coils touching",
            force: s.rate() * (s.length - s.solid_length()),
            estimated: true,
        }];
        Ok(data)
    }

    /// Right-handed, the ends closed and not ground.
    fn shape(&self, choice: &Choice) -> Result<Shape, Refusal> {
        let s = Spring::of(choice)?;
        let start = DVec2::new(0.5 * s.mean, s.rise(0.0));
        let section = circle(start, 0.5 * s.wire);
        let turns = s.coils + 2.0;
        let body = swept_along(0, section, 0.5 * s.mean, turns, |t| s.rise(t))?;
        Ok(Shape::new(body, Vec::new()))
    }
}
