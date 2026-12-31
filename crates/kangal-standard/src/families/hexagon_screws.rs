// SPDX-License-Identifier: AGPL-3.0-or-later
//! Hexagon head screws: threaded up to the head (ISO 4017) and bolts with a
//! plain shank (ISO 4014).

use super::lengths;
use super::shank::{self, row};
use super::stock;
use crate::family::{About, Choice, Family, Group, Lengths, Refusal, Source};
use crate::part::{Data, Dimension, Matching, Seat};
use crate::shape::{hexagon, Body, Outline, Shape};
use crate::strength;

/// A size; mm.
pub(super) struct Row {
    pub size: &'static str,
    /// Height of the head.
    k: f64,
    /// Width across the flats.
    s: f64,
    /// Diameter of the ring that presses.
    dw: f64,
    /// Usual lengths with the thread up to the head, and with a shank.
    full: [f64; 2],
    shank: [f64; 2],
}

const fn hex(size: &'static str, [k, s, dw]: [f64; 3], full: [f64; 2], shank: [f64; 2]) -> Row {
    Row {
        size,
        k,
        s,
        dw,
        full,
        shank,
    }
}

const ROWS: &[Row] = &[
    //           k     s     dw       full thread     with a shank
    hex("M1.6", [1.1, 3.2, 2.4], [2.0, 16.0], [12.0, 16.0]),
    hex("M2", [1.4, 4.0, 3.1], [4.0, 20.0], [16.0, 20.0]),
    hex("M2.5", [1.7, 5.0, 4.1], [5.0, 25.0], [16.0, 25.0]),
    hex("M3", [2.0, 5.5, 4.6], [6.0, 30.0], [20.0, 30.0]),
    hex("M4", [2.8, 7.0, 5.9], [8.0, 40.0], [25.0, 40.0]),
    hex("M5", [3.5, 8.0, 6.9], [10.0, 50.0], [25.0, 50.0]),
    hex("M6", [4.0, 10.0, 8.9], [12.0, 60.0], [30.0, 60.0]),
    hex("M8", [5.3, 13.0, 11.6], [16.0, 80.0], [40.0, 80.0]),
    hex("M10", [6.4, 16.0, 14.6], [20.0, 100.0], [45.0, 100.0]),
    hex("M12", [7.5, 18.0, 16.6], [25.0, 120.0], [50.0, 120.0]),
    hex("M14", [8.8, 21.0, 19.6], [30.0, 140.0], [60.0, 140.0]),
    hex("M16", [10.0, 24.0, 22.5], [30.0, 200.0], [65.0, 160.0]),
    hex("M18", [11.5, 27.0, 24.9], [35.0, 200.0], [70.0, 180.0]),
    hex("M20", [12.5, 30.0, 27.7], [40.0, 200.0], [80.0, 200.0]),
    hex("M22", [14.0, 34.0, 31.4], [45.0, 200.0], [90.0, 220.0]),
    hex("M24", [15.0, 36.0, 33.3], [50.0, 200.0], [90.0, 240.0]),
    hex("M27", [17.0, 41.0, 38.0], [55.0, 200.0], [100.0, 260.0]),
    hex("M30", [18.7, 46.0, 42.8], [60.0, 200.0], [110.0, 300.0]),
    hex("M33", [21.0, 50.0, 46.6], [65.0, 200.0], [130.0, 320.0]),
    hex("M36", [22.5, 55.0, 51.1], [70.0, 200.0], [140.0, 360.0]),
    hex("M42", [26.0, 65.0, 60.0], [80.0, 200.0], [160.0, 440.0]),
    hex("M48", [30.0, 75.0, 69.5], [100.0, 200.0], [180.0, 480.0]),
];

const SOURCE: Source = Source {
    compared: &[
        "fasteners.eu, data of ISO 4014 and ISO 4017",
        "fasten.it, data of ISO 4014 and ISO 4017",
    ],
    to_check: &["l"],
};

pub static FULL_THREAD: HexagonScrew = HexagonScrew {
    about: About {
        id: "hexagon_screw",
        name: "Hexagon head screw",
        standard: "ISO 4017",
        group: Group::Screws,
        words: &["hex", "bolt", "din 933", "full thread"],
        source: SOURCE,
    },
    full: true,
};

pub static SHANK: HexagonScrew = HexagonScrew {
    about: About {
        id: "hexagon_bolt",
        name: "Hexagon head bolt",
        standard: "ISO 4014",
        group: Group::Screws,
        words: &["hex", "screw", "din 931", "shank"],
        source: SOURCE,
    },
    full: false,
};

pub struct HexagonScrew {
    about: About,
    /// The thread goes up to the head.
    full: bool,
}

/// The length of the thread on a bolt with a plain shank.
pub(super) fn thread_length(d: f64, length: f64) -> f64 {
    2.0 * d
        + match length {
            l if l <= 125.0 => 6.0,
            l if l <= 200.0 => 12.0,
            _ => 25.0,
        }
}

fn find(size: &str) -> Result<&'static Row, Refusal> {
    row(ROWS, |r| r.size, size)
}

impl HexagonScrew {
    fn threaded(&self, d: f64, length: f64) -> f64 {
        if self.full {
            length
        } else {
            thread_length(d, length)
        }
    }
}

impl Family for HexagonScrew {
    fn about(&self) -> &About {
        &self.about
    }

    fn sizes(&self) -> Vec<&'static str> {
        ROWS.iter().map(|r| r.size).collect()
    }

    fn lengths(&self, choice: &Choice) -> Option<Lengths> {
        let r = find(&choice.size).ok()?;
        let (range, sold) = if self.full {
            (r.full, stock::HEXAGON)
        } else {
            (r.shank, stock::HEXAGON_SHANK)
        };
        Some(lengths::of_screw(range, sold, r.size))
    }

    fn classes(&self) -> &'static [&'static str] {
        &["8.8", "5.6", "10.9", "A2-70", "A4-80"]
    }

    fn data(&self, choice: &Choice) -> Result<Data, Refusal> {
        let (r, size) = (find(&choice.size)?, shank::size(choice)?);
        let length = choice.length.unwrap_or_default();
        let class = choice.class.as_deref().unwrap_or_default();
        let seat = Seat::into(size.diameter);
        let name = format!(
            "{} {} - {} x {length} - {class}",
            self.about.name, self.about.standard, r.size
        );
        let mut data = Data::new(name, strength::material(Some(class)), seat);
        data.dimensions.extend(shank::thread_dimensions(&size));
        data.dimensions.extend([
            Dimension::new("l", "Length under the head", length),
            Dimension::new("b", "Length of the thread", {
                shank::run(size, length, self.threaded(size.diameter, length)).length()
            }),
            Dimension::new("k", "Height of the head", r.k),
            Dimension::new("s", "Width across the flats", r.s),
        ]);
        data.thread = Some(shank::thread_data(size));
        shank::strengthen(&mut data, choice, r.dw, 1.0, 1.0);
        let nut = data.class.map_or("8", |c| c.nut());
        data.matching = vec![
            Matching::Washer(Choice::new("plain_washer", r.size)),
            Matching::Nut(Choice::new("hexagon_nut", r.size).class(nut)),
        ];
        Ok(data)
    }

    fn shape(&self, choice: &Choice) -> Result<Shape, Refusal> {
        let (r, size) = (find(&choice.size)?, shank::size(choice)?);
        let length = choice.length.unwrap_or_default();
        let top = Outline::start(0.0, 0.0).line(0.5 * size.diameter, 0.0);
        let rod = Body::turned(0, shank::shank(top, &size, length))?;
        let body = hexagon(1, r.s, [0.0, r.k], false)?.with(&rod)?;
        let run = shank::run(size, length, self.threaded(size.diameter, length));
        Ok(Shape::new(body, vec![run]))
    }
}
