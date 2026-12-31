// SPDX-License-Identifier: AGPL-3.0-or-later
//! Solid pins: parallel (ISO 8734, hardened, m6) and taper 1:50 (ISO 2339).

use super::lengths;
use super::shank::row;
use crate::family::{About, Choice, Family, Group, Lengths, Refusal, Source};
use crate::part::{Data, Dimension, Seat};
use crate::shape::{Body, Outline, Shape};
use crate::strength;

/// A size; mm.
struct Row {
    size: &'static str,
    d: f64,
    /// Length of the chamfer.
    c: f64,
    /// Usual lengths.
    l: [f64; 2],
}

const fn pin(size: &'static str, d: f64, c: f64, l: [f64; 2]) -> Row {
    Row { size, d, c, l }
}

const PARALLEL_ROWS: &[Row] = &[
    pin("1", 1.0, 0.2, [3.0, 10.0]),
    pin("1.5", 1.5, 0.3, [4.0, 16.0]),
    pin("2", 2.0, 0.35, [5.0, 20.0]),
    pin("2.5", 2.5, 0.4, [6.0, 24.0]),
    pin("3", 3.0, 0.5, [8.0, 30.0]),
    pin("4", 4.0, 0.63, [10.0, 40.0]),
    pin("5", 5.0, 0.8, [12.0, 50.0]),
    pin("6", 6.0, 1.2, [14.0, 60.0]),
    pin("8", 8.0, 1.6, [18.0, 80.0]),
    pin("10", 10.0, 2.0, [22.0, 100.0]),
    pin("12", 12.0, 2.5, [26.0, 100.0]),
    pin("16", 16.0, 3.0, [40.0, 100.0]),
    pin("20", 20.0, 3.5, [50.0, 100.0]),
];

const TAPER_ROWS: &[Row] = &[
    pin("2", 2.0, 0.3, [10.0, 35.0]),
    pin("2.5", 2.5, 0.4, [10.0, 35.0]),
    pin("3", 3.0, 0.45, [12.0, 45.0]),
    pin("4", 4.0, 0.6, [14.0, 55.0]),
    pin("5", 5.0, 0.75, [18.0, 60.0]),
    pin("6", 6.0, 0.9, [22.0, 90.0]),
    pin("8", 8.0, 1.2, [22.0, 120.0]),
    pin("10", 10.0, 1.5, [26.0, 160.0]),
    pin("12", 12.0, 1.8, [32.0, 180.0]),
    pin("16", 16.0, 2.5, [40.0, 200.0]),
    pin("20", 20.0, 3.0, [45.0, 200.0]),
    pin("25", 25.0, 4.0, [50.0, 200.0]),
    pin("30", 30.0, 4.5, [55.0, 200.0]),
    pin("40", 40.0, 6.0, [60.0, 200.0]),
    pin("50", 50.0, 7.5, [65.0, 200.0]),
];

pub static PARALLEL: Pin = Pin {
    about: About {
        id: "parallel_pin",
        name: "Parallel pin, hardened",
        standard: "ISO 8734",
        group: Group::Pins,
        words: &["dowel", "cylindrical", "din 6325"],
        source: Source {
            compared: &["fasten.it, data of ISO 8734"],
            to_check: &["d", "c", "l"],
        },
    },
    rows: PARALLEL_ROWS,
    tolerance: "m6",
    taper: 0.0,
};

pub static TAPER: Pin = Pin {
    about: About {
        id: "taper_pin",
        name: "Taper pin",
        standard: "ISO 2339",
        group: Group::Pins,
        words: &["conical", "din 1", "1:50"],
        source: Source {
            compared: &["fasten.it, data of ISO 2339"],
            to_check: &["d", "c", "l"],
        },
    },
    rows: TAPER_ROWS,
    tolerance: "h10",
    taper: 1.0 / 50.0,
};

pub struct Pin {
    about: About,
    rows: &'static [Row],
    tolerance: &'static str,
    /// How much the diameter grows per length.
    taper: f64,
}

impl Pin {
    fn find(&self, size: &str) -> Result<&'static Row, Refusal> {
        row(self.rows, |r| r.size, size)
    }
}

impl Family for Pin {
    fn about(&self) -> &About {
        &self.about
    }

    fn sizes(&self) -> Vec<&'static str> {
        self.rows.iter().map(|r| r.size).collect()
    }

    fn lengths(&self, choice: &Choice) -> Option<Lengths> {
        self.find(&choice.size).ok().map(|r| lengths::of_pin(r.l))
    }

    fn data(&self, choice: &Choice) -> Result<Data, Refusal> {
        let r = self.find(&choice.size)?;
        let length = choice.length.unwrap_or_default();
        let name = format!(
            "{} {} - {} x {length}",
            self.about.name, self.about.standard, r.size
        );
        let mut data = Data::new(name, strength::material(None), Seat::into(r.d));
        data.dimensions = vec![
            Dimension::new("d", "Diameter", r.d).toleranced(self.tolerance),
            Dimension::new("l", "Length", length),
            Dimension::new("c", "Length of the chamfer", r.c),
        ];
        Ok(data)
    }

    /// z = 0 is the end that goes in first, the thin one of a taper pin.
    fn shape(&self, choice: &Choice) -> Result<Shape, Refusal> {
        let r = self.find(&choice.size)?;
        let length = choice.length.unwrap_or_default();
        let radius = |z: f64| 0.5 * (r.d + self.taper * z);
        // 15 degrees, as the pin has to find its hole.
        let narrow = r.c * 15f64.to_radians().tan();
        let top = length - r.c;
        let outline = Outline::polygon(&[
            [0.0, 0.0],
            [radius(0.0) - narrow, 0.0],
            [radius(r.c), r.c],
            [radius(top), top],
            [radius(length) - narrow, length],
            [0.0, length],
        ]);
        Ok(Shape::new(Body::turned(0, outline)?, Vec::new()))
    }
}
