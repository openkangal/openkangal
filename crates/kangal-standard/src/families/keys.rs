// SPDX-License-Identifier: AGPL-3.0-or-later
//! Keys: parallel with round ends (DIN 6885, form A) and disc keys
//! (DIN 6888). The key runs along Z from z = 0, its foot is at x = 0 and it
//! stands up along X: on a shaft of diameter D the foot is at D/2 - t1.

use super::lengths;
use super::shank::row;
use crate::family::{About, Choice, Family, Group, Lengths, Refusal, Source};
use crate::part::{Data, Dimension, Groove, Seat};
use crate::shape::{Body, Outline, Shape};
use crate::strength;

/// A size; mm.
struct Parallel {
    size: &'static str,
    b: f64,
    h: f64,
    /// Shafts over, up to.
    shaft: [f64; 2],
    /// Depth in the shaft and in the hub.
    t1: f64,
    t2: f64,
    /// Usual lengths.
    l: [f64; 2],
}

const fn key(
    size: &'static str,
    [b, h, t1, t2]: [f64; 4],
    shaft: [f64; 2],
    l: [f64; 2],
) -> Parallel {
    Parallel {
        size,
        b,
        h,
        shaft,
        t1,
        t2,
        l,
    }
}

const PARALLEL_ROWS: &[Parallel] = &[
    //            b     h     t1   t2     shaft           length
    key("2x2", [2.0, 2.0, 1.2, 1.0], [6.0, 8.0], [6.0, 20.0]),
    key("3x3", [3.0, 3.0, 1.8, 1.4], [8.0, 10.0], [6.0, 36.0]),
    key("4x4", [4.0, 4.0, 2.5, 1.8], [10.0, 12.0], [8.0, 45.0]),
    key("5x5", [5.0, 5.0, 3.0, 2.3], [12.0, 17.0], [10.0, 56.0]),
    key("6x6", [6.0, 6.0, 3.5, 2.8], [17.0, 22.0], [14.0, 70.0]),
    key("8x7", [8.0, 7.0, 4.0, 3.3], [22.0, 30.0], [18.0, 90.0]),
    key("10x8", [10.0, 8.0, 5.0, 3.3], [30.0, 38.0], [22.0, 110.0]),
    key("12x8", [12.0, 8.0, 5.0, 3.3], [38.0, 44.0], [28.0, 140.0]),
    key("14x9", [14.0, 9.0, 5.5, 3.8], [44.0, 50.0], [36.0, 160.0]),
    key("16x10", [16.0, 10.0, 6.0, 4.3], [50.0, 58.0], [45.0, 180.0]),
    key("18x11", [18.0, 11.0, 7.0, 4.4], [58.0, 65.0], [50.0, 200.0]),
    key("20x12", [20.0, 12.0, 7.5, 4.9], [65.0, 75.0], [56.0, 220.0]),
    key("22x14", [22.0, 14.0, 9.0, 5.4], [75.0, 85.0], [63.0, 250.0]),
    key("25x14", [25.0, 14.0, 9.0, 5.4], [85.0, 95.0], [70.0, 280.0]),
    key(
        "28x16",
        [28.0, 16.0, 10.0, 6.4],
        [95.0, 110.0],
        [80.0, 315.0],
    ),
    key(
        "32x18",
        [32.0, 18.0, 11.0, 7.4],
        [110.0, 130.0],
        [90.0, 355.0],
    ),
    key(
        "36x20",
        [36.0, 20.0, 12.0, 8.4],
        [130.0, 150.0],
        [100.0, 400.0],
    ),
];

/// A disc key; mm.
struct Disc {
    size: &'static str,
    b: f64,
    h: f64,
    /// Diameter of the disc and the length left of it.
    d: f64,
    l: f64,
    t1: f64,
    t2: f64,
    shaft: [f64; 2],
}

const fn disc(
    size: &'static str,
    [b, h, d, l]: [f64; 4],
    [t1, t2]: [f64; 2],
    shaft: [f64; 2],
) -> Disc {
    Disc {
        size,
        b,
        h,
        d,
        l,
        t1,
        t2,
        shaft,
    }
}

const DISC_ROWS: &[Disc] = &[
    //              b    h     d     l        t1   t2    shaft
    disc("1.5x2.6", [1.5, 2.6, 7.0, 6.76], [2.0, 0.8], [4.0, 6.0]),
    disc("2x2.6", [2.0, 2.6, 7.0, 6.76], [1.8, 1.0], [6.0, 8.0]),
    disc("2x3.7", [2.0, 3.7, 10.0, 9.66], [2.9, 1.0], [6.0, 8.0]),
    disc("3x3.7", [3.0, 3.7, 10.0, 9.66], [2.5, 1.4], [8.0, 10.0]),
    disc("3x5", [3.0, 5.0, 13.0, 12.65], [3.8, 1.4], [8.0, 10.0]),
    disc("3x6.5", [3.0, 6.5, 16.0, 15.72], [5.3, 1.4], [8.0, 10.0]),
    disc("4x5", [4.0, 5.0, 13.0, 12.65], [3.5, 1.7], [10.0, 12.0]),
    disc("4x6.5", [4.0, 6.5, 16.0, 15.72], [5.0, 1.7], [10.0, 12.0]),
    disc("5x6.5", [5.0, 6.5, 16.0, 15.72], [4.5, 2.2], [12.0, 17.0]),
    disc("5x7.5", [5.0, 7.5, 19.0, 18.57], [5.5, 2.2], [12.0, 17.0]),
    disc("5x9", [5.0, 9.0, 22.0, 21.63], [7.0, 2.2], [12.0, 17.0]),
    disc("6x7.5", [6.0, 7.5, 19.0, 18.57], [5.1, 2.6], [17.0, 22.0]),
    disc("6x9", [6.0, 9.0, 22.0, 21.63], [6.6, 2.6], [17.0, 22.0]),
    disc("6x11", [6.0, 11.0, 28.0, 27.35], [8.6, 2.6], [17.0, 22.0]),
    disc("8x9", [8.0, 9.0, 22.0, 21.63], [6.2, 3.0], [22.0, 30.0]),
    disc("8x11", [8.0, 11.0, 28.0, 27.35], [8.2, 3.0], [22.0, 30.0]),
    disc("8x13", [8.0, 13.0, 32.0, 31.43], [10.2, 3.0], [22.0, 30.0]),
    disc("10x11", [10.0, 11.0, 28.0, 27.35], [7.8, 3.4], [30.0, 38.0]),
    disc("10x13", [10.0, 13.0, 32.0, 31.43], [9.8, 3.4], [30.0, 38.0]),
    disc(
        "10x16",
        [10.0, 16.0, 45.0, 43.08],
        [12.8, 3.4],
        [30.0, 38.0],
    ),
];

pub static PARALLEL_KEY: ParallelKey = ParallelKey {
    about: About {
        id: "parallel_key",
        name: "Parallel key",
        standard: "DIN 6885",
        group: Group::Keys,
        words: &["feather", "keyway", "iso 773"],
        source: Source {
            compared: &["fasten.it, data of DIN 6885-1"],
            to_check: &["t1", "t2"],
        },
    },
};

pub static DISC_KEY: DiscKey = DiscKey {
    about: About {
        id: "disc_key",
        name: "Disc key",
        standard: "DIN 6888",
        group: Group::Keys,
        words: &["woodruff", "half round", "keyway"],
        source: Source {
            compared: &[
                "fasten.it, data of DIN 6888",
                "fasteners.eu, data of DIN 6888",
            ],
            to_check: &["t1", "t2"],
        },
    },
};

pub struct ParallelKey {
    about: About,
}

pub struct DiscKey {
    about: About,
}

/// Over a shaft of the first diameter, up to one of the second.
fn seat([over, up_to]: [f64; 2]) -> Seat {
    Seat {
        up_to,
        ..Seat::on(over)
    }
}

/// What both kinds have in common.
fn common(data: &mut Data, [b, h]: [f64; 2], [t1, t2]: [f64; 2]) {
    data.dimensions = vec![
        Dimension::new("b", "Width", b).toleranced("h9"),
        Dimension::new("h", "Height", h),
        Dimension::new("t1", "Depth in the shaft", t1),
        Dimension::new("t2", "Depth in the hub", t2),
    ];
    data.grooves = vec![Groove::Keyway {
        width: b,
        shaft: t1,
        hub: t2,
    }];
}

impl Family for ParallelKey {
    fn about(&self) -> &About {
        &self.about
    }

    fn sizes(&self) -> Vec<&'static str> {
        PARALLEL_ROWS.iter().map(|r| r.size).collect()
    }

    fn lengths(&self, choice: &Choice) -> Option<Lengths> {
        let r = row(PARALLEL_ROWS, |r| r.size, &choice.size).ok()?;
        Some(lengths::of_key(r.l))
    }

    fn data(&self, choice: &Choice) -> Result<Data, Refusal> {
        let r = row(PARALLEL_ROWS, |r| r.size, &choice.size)?;
        let length = choice.length.unwrap_or_default();
        let name = format!(
            "{} {} - A {} x {} x {length}",
            self.about.name, self.about.standard, r.b, r.h
        );
        let mut data = Data::new(name, strength::material(None), seat(r.shaft));
        common(&mut data, [r.b, r.h], [r.t1, r.t2]);
        data.dimensions.push(Dimension::new("l", "Length", length));
        Ok(data)
    }

    fn shape(&self, choice: &Choice) -> Result<Shape, Refusal> {
        let r = row(PARALLEL_ROWS, |r| r.size, &choice.size)?;
        let (half, length) = (0.5 * r.b, choice.length.unwrap_or_default());
        let top = length - half;
        let outline = Outline::start(half, half)
            .line(half, top)
            .arc([0.0, top], true, -half, top)
            .line(-half, half)
            .arc([0.0, half], true, half, half);
        Ok(Shape::new(Body::flat(0, outline, 0.0, r.h), Vec::new()))
    }
}

impl Family for DiscKey {
    fn about(&self) -> &About {
        &self.about
    }

    fn sizes(&self) -> Vec<&'static str> {
        DISC_ROWS.iter().map(|r| r.size).collect()
    }

    fn data(&self, choice: &Choice) -> Result<Data, Refusal> {
        let r = row(DISC_ROWS, |r| r.size, &choice.size)?;
        let name = format!(
            "{} {} - {} x {}",
            self.about.name, self.about.standard, r.b, r.h
        );
        let mut data = Data::new(name, strength::material(None), seat(r.shaft));
        common(&mut data, [r.b, r.h], [r.t1, r.t2]);
        data.dimensions.extend([
            Dimension::new("d", "Diameter of the disc", r.d),
            Dimension::new("l", "Length", r.l),
        ]);
        Ok(data)
    }

    /// The part of a disc, its lowest point at x = 0, cut off at x = h.
    fn shape(&self, choice: &Choice) -> Result<Shape, Refusal> {
        let r = row(DISC_ROWS, |r| r.size, &choice.size)?;
        let (radius, middle) = (0.5 * r.d, 0.5 * r.l);
        let over = r.h - radius;
        let half = (radius * radius - over * over).sqrt();
        let outline = Outline::start(r.h, middle + half)
            .arc([radius, middle], true, 0.0, middle)
            .arc([radius, middle], true, r.h, middle - half);
        let side = 0.5 * r.b;
        let body = Body::standing(0, outline.region(), -side, side);
        Ok(Shape::new(body, Vec::new()))
    }
}
