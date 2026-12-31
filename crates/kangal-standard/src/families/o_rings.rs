// SPDX-License-Identifier: AGPL-3.0-or-later
//! O-rings by section and inner diameter (sections of ISO 3601-1 and the
//! usual metric ones), with the groove of a resting seal on a shaft.

use super::lengths;
use super::shank::row;
use crate::family::{About, Choice, Family, Group, Lengths, Refusal, Source};
use crate::material::NITRILE;
use crate::part::{Data, Dimension, Groove, Seat};
use crate::shape::{circle, Body, Shape};
use glam::DVec2;

/// A section; mm.
struct Row {
    size: &'static str,
    /// Its diameter.
    d2: f64,
    /// Usual inner diameters.
    d1: [f64; 2],
}

const fn section(size: &'static str, d2: f64, d1: [f64; 2]) -> Row {
    Row { size, d2, d1 }
}

const ROWS: &[Row] = &[
    section("1", 1.0, [2.0, 50.0]),
    section("1.5", 1.5, [3.0, 100.0]),
    section("1.78", 1.78, [3.0, 130.0]),
    section("2", 2.0, [3.0, 150.0]),
    section("2.5", 2.5, [5.0, 200.0]),
    section("2.62", 2.62, [6.0, 240.0]),
    section("3", 3.0, [8.0, 300.0]),
    section("3.53", 3.53, [10.0, 400.0]),
    section("4", 4.0, [12.0, 400.0]),
    section("5", 5.0, [20.0, 500.0]),
    section("5.33", 5.33, [25.0, 500.0]),
    section("6.99", 6.99, [110.0, 600.0]),
    section("8", 8.0, [110.0, 600.0]),
];

pub static O_RING: ORing = ORing {
    about: About {
        id: "o_ring",
        name: "O-ring",
        standard: "ISO 3601-1",
        group: Group::Seals,
        words: &["oring", "seal", "nbr", "din 3771"],
        source: Source {
            compared: &[
                "globaloring.com, sections and grooves of AS568",
                "zoro.com, sizes of AS568",
            ],
            to_check: &["t", "b1"],
        },
    },
};

pub struct ORing {
    about: About,
}

/// How deep the groove is for a section, and how wide: a thin ring needs
/// more squeeze to stay tight, and all need room to give way sideways.
pub fn groove(d2: f64) -> [f64; 2] {
    let squeeze = if d2 < 2.0 { 0.27 } else { 0.21 - 0.005 * d2 };
    [(1.0 - squeeze) * d2, 1.36 * d2]
}

impl Family for ORing {
    fn about(&self) -> &About {
        &self.about
    }

    fn sizes(&self) -> Vec<&'static str> {
        ROWS.iter().map(|r| r.size).collect()
    }

    fn lengths(&self, choice: &Choice) -> Option<Lengths> {
        let r = row(ROWS, |r| r.size, &choice.size).ok()?;
        Some(lengths::of_ring(r.d1))
    }

    fn length_name(&self) -> &'static str {
        "Inner diameter"
    }

    fn data(&self, choice: &Choice) -> Result<Data, Refusal> {
        let r = row(ROWS, |r| r.size, &choice.size)?;
        let d1 = choice.length.unwrap_or_default();
        let name = format!(
            "{} {} - {d1} x {} - NBR 70",
            self.about.name, self.about.standard, r.size
        );
        let [depth, width] = groove(r.d2);
        let mut data = Data::new(name, NITRILE, Seat::on(d1));
        data.dimensions = vec![
            Dimension::new("d1", "Inner diameter", d1),
            Dimension::new("d2", "Section", r.d2),
            Dimension::new("t", "Depth of the groove with its gap", depth),
            Dimension::new("b1", "Width of the groove", width),
        ];
        data.grooves = vec![Groove::Round {
            floor: d1,
            width,
            to_end: width,
        }];
        Ok(data)
    }

    /// As made, not squeezed; it starts at z = 0.
    fn shape(&self, choice: &Choice) -> Result<Shape, Refusal> {
        let r = row(ROWS, |r| r.size, &choice.size)?;
        let d1 = choice.length.unwrap_or_default();
        let middle = DVec2::new(0.5 * (d1 + r.d2), 0.5 * r.d2);
        let ring = Body::turned_region(0, circle(middle, 0.5 * r.d2))?;
        Ok(Shape::new(ring, Vec::new()))
    }
}
