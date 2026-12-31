// SPDX-License-Identifier: AGPL-3.0-or-later
//! Slotted spring pins, heavy duty (ISO 8752), drawn as they sit in the
//! hole of their nominal diameter.

use super::lengths;
use super::shank::row;
use crate::family::{About, Choice, Family, Group, Lengths, Refusal, Source};
use crate::part::{Data, Dimension, Rating, Seat};
use crate::shape::{Body, Outline, Shape};
use crate::strength;

/// A size; mm.
struct Row {
    size: &'static str,
    d: f64,
    /// Diameter before it is driven in, most and least.
    d1: [f64; 2],
    /// Thickness of the wall.
    s: f64,
    /// Shear in two sections, kN.
    shear: f64,
    /// Usual lengths.
    l: [f64; 2],
}

const fn pin(size: &'static str, d: f64, d1: [f64; 2], s: f64, shear: f64, l: [f64; 2]) -> Row {
    Row {
        size,
        d,
        d1,
        s,
        shear,
        l,
    }
}

const ROWS: &[Row] = &[
    pin("1", 1.0, [1.3, 1.2], 0.2, 0.7, [4.0, 20.0]),
    pin("1.5", 1.5, [1.8, 1.7], 0.3, 1.58, [4.0, 20.0]),
    pin("2", 2.0, [2.4, 2.3], 0.4, 2.82, [4.0, 30.0]),
    pin("2.5", 2.5, [2.9, 2.8], 0.5, 4.38, [4.0, 30.0]),
    pin("3", 3.0, [3.5, 3.3], 0.6, 6.32, [4.0, 40.0]),
    pin("3.5", 3.5, [4.0, 3.8], 0.75, 9.06, [4.0, 40.0]),
    pin("4", 4.0, [4.6, 4.4], 0.8, 11.24, [4.0, 50.0]),
    pin("4.5", 4.5, [5.1, 4.9], 1.0, 15.36, [5.0, 50.0]),
    pin("5", 5.0, [5.6, 5.4], 1.0, 17.54, [5.0, 80.0]),
    pin("6", 6.0, [6.7, 6.4], 1.2, 26.04, [10.0, 100.0]),
    pin("8", 8.0, [8.8, 8.5], 1.5, 42.76, [10.0, 120.0]),
    pin("10", 10.0, [10.8, 10.5], 2.0, 70.16, [10.0, 160.0]),
    pin("12", 12.0, [12.8, 12.5], 2.5, 104.1, [10.0, 180.0]),
    pin("13", 13.0, [13.8, 13.5], 2.5, 115.1, [10.0, 180.0]),
    pin("14", 14.0, [14.8, 14.5], 3.0, 144.7, [10.0, 200.0]),
    pin("16", 16.0, [16.8, 16.5], 3.0, 171.0, [10.0, 200.0]),
    pin("18", 18.0, [18.9, 18.5], 3.5, 222.5, [10.0, 200.0]),
    pin("20", 20.0, [20.9, 20.5], 4.0, 280.6, [10.0, 200.0]),
    pin("25", 25.0, [25.9, 25.5], 5.0, 438.5, [14.0, 200.0]),
    pin("30", 30.0, [30.9, 30.5], 6.0, 631.4, [14.0, 200.0]),
];

pub static SPRING_PIN: SpringPin = SpringPin {
    about: About {
        id: "spring_pin",
        name: "Slotted spring pin",
        standard: "ISO 8752",
        group: Group::Pins,
        words: &["roll", "tension", "sleeve", "din 1481"],
        source: Source {
            compared: &[
                "fasten.it, data of ISO 8752",
                "fasteners.eu, data of ISO 8752",
            ],
            to_check: &["l"],
        },
    },
};

pub struct SpringPin {
    about: About,
}

fn find(size: &str) -> Result<&'static Row, Refusal> {
    row(ROWS, |r| r.size, size)
}

impl Family for SpringPin {
    fn about(&self) -> &About {
        &self.about
    }

    fn sizes(&self) -> Vec<&'static str> {
        ROWS.iter().map(|r| r.size).collect()
    }

    fn lengths(&self, choice: &Choice) -> Option<Lengths> {
        find(&choice.size).ok().map(|r| lengths::of_pin(r.l))
    }

    fn data(&self, choice: &Choice) -> Result<Data, Refusal> {
        let r = find(&choice.size)?;
        let length = choice.length.unwrap_or_default();
        let name = format!(
            "{} {} - {} x {length}",
            self.about.name, self.about.standard, r.size
        );
        let mut data = Data::new(name, strength::material(None), Seat::into(r.d));
        let [most, least] = r.d1;
        data.dimensions = vec![
            Dimension::new("d", "Diameter of the hole", r.d).toleranced("H12"),
            Dimension::new("d1", "Diameter before mounting", most).within(0.0, least - most),
            Dimension::new("s", "Thickness of the wall", r.s),
            Dimension::new("l", "Length", length),
        ];
        data.ratings = vec![Rating {
            name: "Shear in two sections",
            force: 1000.0 * r.shear,
            estimated: false,
        }];
        Ok(data)
    }

    fn shape(&self, choice: &Choice) -> Result<Shape, Refusal> {
        let r = find(&choice.size)?;
        let length = choice.length.unwrap_or_default();
        let (outer, inner) = (0.5 * r.d, 0.5 * r.d - r.s);
        // The slot is all but closed in the hole.
        let half = 0.04 * r.d;
        let at = |radius: f64| (radius * radius - half * half).sqrt();
        let (xo, xi) = (at(outer), at(inner));
        let section = Outline::start(xo, half)
            .arc([0.0, 0.0], true, xo, -half)
            .line(xi, -half)
            .arc([0.0, 0.0], false, xi, half);
        let body = Body::drawn(0, section, 0.0, length);
        Ok(Shape::new(body, Vec::new()))
    }
}
