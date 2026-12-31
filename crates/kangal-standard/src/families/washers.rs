// SPDX-License-Identifier: AGPL-3.0-or-later
//! Washers: plain (ISO 7089), large (ISO 7093-1) and spring lock (DIN 127, form B).

use super::shank::{self, row};
use crate::family::{About, Choice, Family, Group, Refusal, Source};
use crate::part::{Data, Dimension, Seat};
use crate::shape::{Body, Outline, Shape};
use crate::strength;

/// A size; mm.
struct Row {
    size: &'static str,
    /// Inner and outer diameter.
    d1: f64,
    d2: f64,
    /// Thickness.
    h: f64,
}

const fn washer(size: &'static str, d1: f64, d2: f64, h: f64) -> Row {
    Row { size, d1, d2, h }
}

const PLAIN_ROWS: &[Row] = &[
    washer("M1.6", 1.7, 4.0, 0.3),
    washer("M2", 2.2, 5.0, 0.3),
    washer("M2.5", 2.7, 6.0, 0.5),
    washer("M3", 3.2, 7.0, 0.5),
    washer("M4", 4.3, 9.0, 0.8),
    washer("M5", 5.3, 10.0, 1.0),
    washer("M6", 6.4, 12.0, 1.6),
    washer("M8", 8.4, 16.0, 1.6),
    washer("M10", 10.5, 20.0, 2.0),
    washer("M12", 13.0, 24.0, 2.5),
    washer("M14", 15.0, 28.0, 2.5),
    washer("M16", 17.0, 30.0, 3.0),
    washer("M18", 19.0, 34.0, 3.0),
    washer("M20", 21.0, 37.0, 3.0),
    washer("M22", 23.0, 39.0, 3.0),
    washer("M24", 25.0, 44.0, 4.0),
    washer("M27", 28.0, 50.0, 4.0),
    washer("M30", 31.0, 56.0, 4.0),
    washer("M33", 34.0, 60.0, 5.0),
    washer("M36", 37.0, 66.0, 5.0),
    washer("M42", 45.0, 78.0, 8.0),
    washer("M48", 52.0, 92.0, 8.0),
];

const LARGE_ROWS: &[Row] = &[
    washer("M3", 3.2, 9.0, 0.8),
    washer("M4", 4.3, 12.0, 1.0),
    washer("M5", 5.3, 15.0, 1.2),
    washer("M6", 6.4, 18.0, 1.6),
    washer("M8", 8.4, 24.0, 2.0),
    washer("M10", 10.5, 30.0, 2.5),
    washer("M12", 13.0, 37.0, 3.0),
    washer("M14", 15.0, 44.0, 3.0),
    washer("M16", 17.0, 50.0, 3.0),
    washer("M20", 21.0, 60.0, 4.0),
    washer("M24", 25.0, 72.0, 5.0),
    washer("M30", 33.0, 92.0, 6.0),
    washer("M36", 39.0, 110.0, 8.0),
];

const SPRING_ROWS: &[Row] = &[
    washer("M3", 3.1, 6.2, 0.8),
    washer("M4", 4.1, 7.6, 0.9),
    washer("M5", 5.1, 9.2, 1.2),
    washer("M6", 6.1, 11.8, 1.6),
    washer("M8", 8.1, 14.8, 2.0),
    washer("M10", 10.2, 18.1, 2.2),
    washer("M12", 12.2, 21.1, 2.5),
    washer("M14", 14.2, 24.1, 3.0),
    washer("M16", 16.2, 27.4, 3.5),
    washer("M18", 18.2, 29.4, 3.5),
    washer("M20", 20.2, 33.6, 4.0),
    washer("M22", 22.5, 35.9, 4.0),
    washer("M24", 24.5, 40.0, 5.0),
    washer("M27", 27.5, 43.0, 5.0),
    washer("M30", 30.5, 48.2, 6.0),
    washer("M36", 36.5, 58.2, 6.0),
    washer("M42", 42.5, 68.2, 7.0),
    washer("M48", 49.0, 75.0, 7.0),
];

pub static PLAIN: Washer = Washer {
    about: About {
        id: "plain_washer",
        name: "Plain washer",
        standard: "ISO 7089",
        group: Group::Washers,
        words: &["flat", "din 125"],
        source: Source {
            compared: &[
                "fasten.it, data of ISO 7089",
                "fasteners.eu, data of ISO 7089",
            ],
            to_check: &[],
        },
    },
    rows: PLAIN_ROWS,
    classes: &["200 HV", "300 HV", "A2", "A4"],
    split: false,
};

pub static LARGE: Washer = Washer {
    about: About {
        id: "large_washer",
        name: "Large plain washer",
        standard: "ISO 7093-1",
        group: Group::Washers,
        words: &["flat", "fender", "penny", "wide", "din 9021"],
        source: Source {
            compared: &[
                "fasten.it, data of ISO 7093-1",
                "westfieldfasteners.co.uk, data of DIN 9021",
            ],
            to_check: &["h"],
        },
    },
    rows: LARGE_ROWS,
    classes: &["200 HV", "300 HV", "A2", "A4"],
    split: false,
};

pub static SPRING: Washer = Washer {
    about: About {
        id: "spring_washer",
        name: "Spring lock washer",
        standard: "DIN 127 B",
        group: Group::Washers,
        words: &["split", "grower"],
        source: Source {
            compared: &[
                "fasten.it, data of DIN 127",
                "aftfasteners.com, data of DIN 127",
            ],
            to_check: &[],
        },
    },
    rows: SPRING_ROWS,
    classes: &["Spring steel", "A2"],
    split: true,
};

pub struct Washer {
    about: About,
    rows: &'static [Row],
    classes: &'static [&'static str],
    /// Cut open, a turn of a spring.
    split: bool,
}

impl Washer {
    fn find(&self, size: &str) -> Result<&'static Row, Refusal> {
        row(self.rows, |r| r.size, size)
    }
}

impl Family for Washer {
    fn about(&self) -> &About {
        &self.about
    }

    fn sizes(&self) -> Vec<&'static str> {
        self.rows.iter().map(|r| r.size).collect()
    }

    fn classes(&self) -> &'static [&'static str] {
        self.classes
    }

    fn data(&self, choice: &Choice) -> Result<Data, Refusal> {
        let (r, size) = (self.find(&choice.size)?, shank::size(choice)?);
        let class = choice.class.as_deref().unwrap_or_default();
        let seat = Seat::on(size.diameter);
        let name = format!(
            "{} {} - {} - {class}",
            self.about.name, self.about.standard, r.size
        );
        let mut data = Data::new(name, strength::material(Some(class)), seat);
        data.dimensions = vec![
            Dimension::new("d1", "Inner diameter", r.d1),
            Dimension::new("d2", "Outer diameter", r.d2),
            Dimension::new("h", "Thickness", r.h),
        ];
        Ok(data)
    }

    /// A spring washer is drawn flat, as it is when the screw is tight,
    /// with its slot.
    fn shape(&self, choice: &Choice) -> Result<Shape, Refusal> {
        let r = self.find(&choice.size)?;
        let (inner, outer) = (0.5 * r.d1, 0.5 * r.d2);
        let section = [[inner, 0.0], [outer, 0.0], [outer, r.h], [inner, r.h]];
        let ring = Body::turned(0, Outline::polygon(&section))?;
        if !self.split {
            return Ok(Shape::new(ring, Vec::new()));
        }
        let half = 0.15 * r.h + 0.1;
        let (x0, x1) = (0.5 * inner, 1.1 * outer);
        let slot = Outline::polygon(&[[x0, -half], [x1, -half], [x1, half], [x0, half]]);
        let slot = Body::drawn(1, slot, -1.0, r.h + 1.0);
        Ok(Shape::new(ring.without(&slot)?, Vec::new()))
    }
}
