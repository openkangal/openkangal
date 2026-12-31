// SPDX-License-Identifier: AGPL-3.0-or-later
//! Springs to pull, wound close from round wire, with a half hook at each
//! end. The formulas: K. Gopinath and M. M. Mayuram, Machine Design II,
//! helical extension springs.

use super::springs::{coiled, COILS, MEAN, SHEAR, WIRE};
use crate::family::{About, Choice, Family, Group, Input, Refusal, Source};
use crate::material::STEEL;
use crate::part::{Data, Dimension, Seat};
use crate::shape::{bent, curve, Shape};
use glam::DVec3;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

const OPENING: Input = Input {
    key: "opening",
    name: "Force that opens the coils, N",
    length: false,
    usual: 20.0,
};
const LOAD: Input = Input {
    key: "load",
    name: "Load to look at, N",
    length: false,
    usual: 100.0,
};
const BEND: Input = Input {
    key: "bend",
    name: "Radius of the bend into the hook",
    length: true,
    usual: 5.0,
};

/// Rise of a drawn coil over the wire: a little air, so that the coils do
/// not melt into one.
const AIR: f64 = 1.01;
const PER_TURN: f64 = 48.0;

pub static EXTENSION: Extension = Extension {
    about: About {
        id: "extension_spring",
        name: "Extension spring",
        standard: "",
        group: Group::Springs,
        words: &["coil", "helical", "tension", "pull", "hook"],
        source: Source {
            compared: &["computed; the shear modulus from general knowledge"],
            to_check: &["R"],
        },
    },
};

pub struct Extension {
    about: About,
}

struct Spring {
    wire: f64,
    mean: f64,
    coils: f64,
    bend: f64,
    opening: f64,
    load: f64,
}

impl Spring {
    fn of(choice: &Choice) -> Result<Spring, Refusal> {
        let [wire, mean, coils] = coiled(choice)?;
        let [bend, opening, load] = [&BEND, &OPENING, &LOAD].map(|i| choice.value(i));
        if !(wire..=mean).contains(&bend) {
            return Err(Refusal::Value(
                "The bend into the hook must be at least as wide as the wire and at most as the coils",
            ));
        }
        if opening < 0.0 || load < 0.0 {
            return Err(Refusal::Value("The forces must not be below zero"));
        }
        Ok(Spring {
            wire,
            mean,
            coils,
            bend,
            opening,
            load,
        })
    }

    /// N/mm.
    fn rate(&self) -> f64 {
        SHEAR * self.wire.powi(4) / (8.0 * self.mean.powi(3) * self.coils)
    }

    /// Below the force that opens it nothing moves.
    fn longer(&self) -> f64 {
        (self.load - self.opening).max(0.0) / self.rate()
    }

    /// The middle radius of the hook: it goes about the axis from where the
    /// bend ends.
    fn hook(&self) -> f64 {
        (0.5 * self.mean).hypot(self.bend)
    }

    /// Length between the insides of the hooks, the coils touching.
    fn between(&self) -> f64 {
        self.coils * self.wire + 2.0 * (self.bend + self.hook()) - self.wire
    }

    /// The middle of the wire from the middle of the spring up: half the
    /// coils, the bend, half a turn of hook. And where it goes at the end.
    fn upper(&self) -> (Vec<DVec3>, DVec3) {
        let r = 0.5 * self.mean;
        let rise = AIR * self.wire / TAU;
        let end = PI * self.coils;
        let steps = |turns: f64| ((turns * PER_TURN).ceil() as usize).max(8);
        let n = steps(0.5 * self.coils);
        let mut all: Vec<DVec3> = (0..=n)
            .map(|k| end * k as f64 / n as f64)
            .map(|a| DVec3::new(r * a.cos(), r * a.sin(), rise * a))
            .collect();
        let out = DVec3::new(end.cos(), end.sin(), 0.0);
        let on = DVec3::new(-end.sin(), end.cos(), 0.0);
        let start = r * out + rise * end * DVec3::Z;
        let n = 12;
        all.extend((1..=n).map(|k| {
            let (sin, cos) = (FRAC_PI_2 * f64::from(k) / f64::from(n)).sin_cos();
            start + self.bend * (sin * on + (1.0 - cos) * DVec3::Z)
        }));
        let radius = self.hook();
        let side = (r * out + self.bend * on) / radius;
        let middle = (start.z + self.bend) * DVec3::Z;
        let n = 24;
        all.extend((1..=n).map(|k| {
            let (sin, cos) = (PI * f64::from(k) / f64::from(n)).sin_cos();
            middle + radius * (cos * side + sin * DVec3::Z)
        }));
        (all, -DVec3::Z)
    }
}

/// The stress where the load bends the hook of middle radius `hook`, MPa.
fn bent_stress(wire: f64, mean: f64, hook: f64, load: f64) -> f64 {
    let c = 2.0 * hook / wire;
    let more = (4.0 * c * c - c - 1.0) / (4.0 * c * (c - 1.0));
    load * (more * 16.0 * mean / (PI * wire.powi(3)) + 4.0 / (PI * wire * wire))
}

/// The stress where it turns the wire in the bend of radius `bend`, MPa.
fn turned_stress(wire: f64, mean: f64, bend: f64, load: f64) -> f64 {
    let c = 2.0 * bend / wire;
    let more = (4.0 * c - 1.0) / (4.0 * c - 4.0);
    more * 8.0 * load * mean / (PI * wire.powi(3))
}

impl Family for Extension {
    fn about(&self) -> &About {
        &self.about
    }

    fn sizes(&self) -> Vec<&'static str> {
        Vec::new()
    }

    fn inputs(&self, _size: &str) -> Vec<Input> {
        vec![WIRE, MEAN, COILS, BEND, OPENING, LOAD]
    }

    fn data(&self, choice: &Choice) -> Result<Data, Refusal> {
        let s = Spring::of(choice)?;
        let name = format!(
            "{} - {} x {}, {} coils",
            self.about.name, s.wire, s.mean, s.coils
        );
        let mut data = Data::new(name, STEEL, Seat::into(2.0 * s.hook() - s.wire));
        let of_load = [
            ("s", "Longer by the load", s.longer(), ""),
            (
                "sA",
                "Stress in the hook by the load, bent",
                bent_stress(s.wire, s.mean, s.hook(), s.load),
                "MPa",
            ),
            (
                "tB",
                "Stress in the bend by the load, turned",
                turned_stress(s.wire, s.mean, s.bend, s.load),
                "MPa",
            ),
        ];
        data.dimensions = vec![
            Dimension::new("d", "Diameter of the wire", s.wire),
            Dimension::new("D", "Middle diameter of the coils", s.mean),
            Dimension::other("n", "Coils", s.coils, "-"),
            Dimension::new("Lk", "Length of the coils", (s.coils + 1.0) * s.wire),
            Dimension::new("L0", "Length between the hooks", s.between()),
            Dimension::other("R", "Rate", s.rate(), "N/mm"),
        ];
        let shown = of_load.into_iter().filter(|(.., v, _)| *v > 0.0);
        data.dimensions
            .extend(shown.map(|(symbol, name, v, unit)| Dimension::other(symbol, name, v, unit)));
        Ok(data)
    }

    /// Right-handed. The lower hook bears at z = 0.
    fn shape(&self, choice: &Choice) -> Result<Shape, Refusal> {
        let s = Spring::of(choice)?;
        let (upper, end) = s.upper();
        // Half a turn about X makes one half of the other.
        let over = |p: &DVec3| DVec3::new(p.x, -p.y, -p.z);
        let lower = upper.iter().skip(1).rev().map(over);
        let mut points: Vec<DVec3> = lower.chain(upper.iter().copied()).collect();
        let low = points.iter().map(|p| p.z).fold(f64::INFINITY, f64::min);
        for p in &mut points {
            p.z -= low + 0.5 * s.wire;
        }
        let along = -over(&end);
        let path = curve(&points, [along, end])?;
        let body = bent(0, vec![path], (points[0], along), s.wire)?;
        Ok(Shape::new(body, Vec::new()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Wire 2, coils 16, 20 of them: by hand.
    #[test]
    fn rate_way_and_stresses_are_those_worked_out_by_hand() {
        let choice = Choice::new("extension_spring", "").with("coils", 20.0);
        let s = Spring::of(&choice).unwrap();
        assert!((s.rate() - 1.989_746).abs() < 1e-6);
        assert!((s.longer() - 40.206_1).abs() < 1e-4);
        assert!((bent_stress(2.0, 16.0, 8.0, 100.0) - 1155.010).abs() < 1e-3);
        assert!((turned_stress(2.0, 16.0, 5.0, 100.0) - 604.789).abs() < 1e-3);
        let closed = Spring { load: 15.0, ..s };
        assert_eq!(closed.longer(), 0.0);
    }

    /// Coils, bend and hook run into each other without a corner.
    #[test]
    fn the_wire_has_no_corner() {
        let s = Spring::of(&Choice::new("extension_spring", "")).unwrap();
        let (points, _) = s.upper();
        for w in points.windows(3) {
            let (a, b) = ((w[1] - w[0]).normalize(), (w[2] - w[1]).normalize());
            assert!(a.dot(b) > 0.97, "{w:?}");
        }
    }
}
