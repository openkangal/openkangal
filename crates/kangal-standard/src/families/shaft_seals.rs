// SPDX-License-Identifier: AGPL-3.0-or-later
//! Seals with a lip that runs on a turning shaft (ISO 6194-1, type 1): drawn
//! as one body of rubber, without the steel ring and the spring inside.

use super::shank::row;
use crate::family::{About, Choice, Family, Group, Refusal, Source};
use crate::material::NITRILE;
use crate::part::{Data, Dimension, Seat};
use crate::shape::{Body, Outline, Shape};

/// A size: shaft, bore of the housing, width; mm.
struct Row {
    size: &'static str,
    d1: f64,
    d: f64,
    b: f64,
}

const fn seal(size: &'static str, d1: f64, d: f64, b: f64) -> Row {
    Row { size, d1, d, b }
}

const ROWS: &[Row] = &[
    seal("10x22x7", 10.0, 22.0, 7.0),
    seal("12x24x7", 12.0, 24.0, 7.0),
    seal("15x26x7", 15.0, 26.0, 7.0),
    seal("17x30x7", 17.0, 30.0, 7.0),
    seal("20x35x7", 20.0, 35.0, 7.0),
    seal("22x35x7", 22.0, 35.0, 7.0),
    seal("25x40x7", 25.0, 40.0, 7.0),
    seal("28x40x7", 28.0, 40.0, 7.0),
    seal("30x47x7", 30.0, 47.0, 7.0),
    seal("32x47x8", 32.0, 47.0, 8.0),
    seal("35x50x8", 35.0, 50.0, 8.0),
    seal("38x55x8", 38.0, 55.0, 8.0),
    seal("40x55x8", 40.0, 55.0, 8.0),
    seal("42x62x8", 42.0, 62.0, 8.0),
    seal("45x62x8", 45.0, 62.0, 8.0),
    seal("50x72x8", 50.0, 72.0, 8.0),
    seal("55x72x8", 55.0, 72.0, 8.0),
    seal("60x80x8", 60.0, 80.0, 8.0),
    seal("65x85x10", 65.0, 85.0, 10.0),
    seal("70x90x10", 70.0, 90.0, 10.0),
    seal("75x95x10", 75.0, 95.0, 10.0),
    seal("80x100x10", 80.0, 100.0, 10.0),
];

pub static SHAFT_SEAL: ShaftSeal = ShaftSeal {
    about: About {
        id: "shaft_seal",
        name: "Radial shaft seal",
        standard: "ISO 6194-1",
        group: Group::Seals,
        words: &["oil seal", "lip seal", "rotary", "din 3760", "nbr"],
        source: Source {
            compared: &["mcmaster.com, sizes of ISO 6194 (15x26x7)"],
            to_check: &["d1", "D", "b"],
        },
    },
};

pub struct ShaftSeal {
    about: About,
}

impl Family for ShaftSeal {
    fn about(&self) -> &About {
        &self.about
    }

    fn sizes(&self) -> Vec<&'static str> {
        ROWS.iter().map(|r| r.size).collect()
    }

    fn data(&self, choice: &Choice) -> Result<Data, Refusal> {
        let r = row(ROWS, |r| r.size, &choice.size)?;
        let name = format!(
            "{} {} - {} - NBR",
            self.about.name, self.about.standard, r.size
        );
        let mut data = Data::new(name, NITRILE, Seat::on(r.d1));
        data.dimensions = vec![
            Dimension::new("d1", "Diameter of the shaft", r.d1),
            Dimension::new("D", "Bore of the housing", r.d).toleranced("H8"),
            Dimension::new("b", "Width", r.b),
        ];
        Ok(data)
    }

    /// Its closed face is z = 0, the open side with the lip looks to the oil.
    fn shape(&self, choice: &Choice) -> Result<Shape, Refusal> {
        let r = row(ROWS, |r| r.size, &choice.size)?;
        let (shaft, outer) = (0.5 * r.d1, 0.5 * r.d);
        let deep = outer - shaft;
        let wall = 0.18 * deep;
        let at = |part: f64| shaft + part * deep;
        let section = [
            [at(0.12), 0.0],
            [outer, 0.0],
            [outer, r.b],
            [outer - wall, r.b],
            [outer - wall, wall],
            [at(0.34), wall],
            [at(0.25), 0.75 * r.b],
            [shaft, 0.55 * r.b],
        ];
        let ring = Body::turned(0, Outline::polygon(&section))?;
        Ok(Shape::new(ring, Vec::new()))
    }
}
