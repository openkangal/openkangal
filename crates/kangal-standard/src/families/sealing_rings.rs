// SPDX-License-Identifier: AGPL-3.0-or-later
//! Flat copper rings under plugs and hollow screws (DIN 7603, form A).

use super::shank::row;
use crate::family::{About, Choice, Family, Group, Refusal, Source};
use crate::material::COPPER;
use crate::part::{Data, Dimension, Seat};
use crate::shape::{Body, Outline, Shape};

/// A size by its nominal diameters; mm.
struct Row {
    size: &'static str,
    d1: f64,
    d2: f64,
    h: f64,
}

const fn ring(size: &'static str, d1: f64, d2: f64, h: f64) -> Row {
    Row { size, d1, d2, h }
}

const ROWS: &[Row] = &[
    ring("8x11.5", 8.0, 11.5, 1.0),
    ring("10x13.5", 10.0, 13.5, 1.0),
    ring("12x16", 12.0, 16.0, 1.5),
    ring("14x18", 14.0, 18.0, 1.5),
    ring("16x20", 16.0, 20.0, 1.5),
    ring("18x22", 18.0, 22.0, 1.5),
    ring("20x24", 20.0, 24.0, 1.5),
    ring("22x27", 22.0, 27.0, 1.5),
    ring("26x31", 26.0, 31.0, 2.0),
    ring("27x32", 27.0, 32.0, 2.0),
    ring("33x39", 33.0, 39.0, 2.0),
    ring("42x49", 42.0, 49.0, 2.0),
];

pub static SEALING_RING: SealingRing = SealingRing {
    about: About {
        id: "sealing_ring",
        name: "Copper sealing ring",
        standard: "DIN 7603 A",
        group: Group::Seals,
        words: &["crush washer", "gasket", "plug", "flat seal"],
        source: Source {
            compared: &["ganternorm.com, data of DIN 7603"],
            to_check: &["d1", "d2", "h"],
        },
    },
};

pub struct SealingRing {
    about: About,
}

impl Row {
    /// Made a little wide inside and narrow outside, so that it goes over
    /// the thread and into the recess.
    fn made(&self) -> [f64; 2] {
        [self.d1 + 0.2, self.d2 - 0.1]
    }
}

impl Family for SealingRing {
    fn about(&self) -> &About {
        &self.about
    }

    fn sizes(&self) -> Vec<&'static str> {
        ROWS.iter().map(|r| r.size).collect()
    }

    fn data(&self, choice: &Choice) -> Result<Data, Refusal> {
        let r = row(ROWS, |r| r.size, &choice.size)?;
        let name = format!("{} {} - {}", self.about.name, self.about.standard, r.size);
        let [d1, d2] = r.made();
        let mut data = Data::new(name, COPPER, Seat::on(r.d1));
        data.dimensions = vec![
            Dimension::new("d1", "Inner diameter", d1),
            Dimension::new("d2", "Outer diameter", d2),
            Dimension::new("h", "Thickness", r.h),
        ];
        Ok(data)
    }

    fn shape(&self, choice: &Choice) -> Result<Shape, Refusal> {
        let r = row(ROWS, |r| r.size, &choice.size)?;
        let [inner, outer] = r.made().map(|d| 0.5 * d);
        let section = [[inner, 0.0], [outer, 0.0], [outer, r.h], [inner, r.h]];
        let ring = Body::turned(0, Outline::polygon(&section))?;
        Ok(Shape::new(ring, Vec::new()))
    }
}
