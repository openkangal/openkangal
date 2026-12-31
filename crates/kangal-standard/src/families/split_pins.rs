// SPDX-License-Identifier: AGPL-3.0-or-later
//! Split pins (ISO 1234), straight as delivered.

use super::lengths;
use super::shank::row;
use crate::family::{About, Choice, Family, Group, Lengths, Refusal, Source};
use crate::part::{Data, Dimension, Seat};
use crate::shape::{Body, Outline, Shape};
use crate::strength;

/// A size, named by its hole; mm.
struct Row {
    size: &'static str,
    hole: f64,
    /// Diameter of the shank.
    d: f64,
    /// Length of the eye and its width.
    b: f64,
    c: f64,
    /// How much longer one leg is.
    a: f64,
    /// Usual lengths.
    l: [f64; 2],
}

const fn pin(size: &'static str, [hole, d, a, b, c]: [f64; 5], l: [f64; 2]) -> Row {
    Row {
        size,
        hole,
        d,
        b,
        c,
        a,
        l,
    }
}

const ROWS: &[Row] = &[
    //          hole   d    a    b     c
    pin("0.8", [0.8, 0.7, 1.6, 2.4, 1.4], [5.0, 16.0]),
    pin("1", [1.0, 0.9, 1.6, 3.0, 1.8], [6.0, 20.0]),
    pin("1.2", [1.2, 1.0, 2.5, 3.0, 2.0], [8.0, 25.0]),
    pin("1.6", [1.6, 1.4, 2.5, 3.2, 2.8], [8.0, 32.0]),
    pin("2", [2.0, 1.8, 2.5, 4.0, 3.6], [10.0, 40.0]),
    pin("2.5", [2.5, 2.3, 2.5, 5.0, 4.6], [12.0, 50.0]),
    pin("3.2", [3.2, 2.9, 3.2, 6.4, 5.8], [14.0, 63.0]),
    pin("4", [4.0, 3.7, 4.0, 8.0, 7.4], [18.0, 80.0]),
    pin("5", [5.0, 4.6, 4.0, 10.0, 9.2], [22.0, 100.0]),
    pin("6.3", [6.3, 5.9, 4.0, 12.6, 11.8], [32.0, 125.0]),
    pin("8", [8.0, 7.5, 4.0, 16.0, 15.0], [40.0, 160.0]),
    pin("10", [10.0, 9.5, 6.3, 20.0, 19.0], [45.0, 200.0]),
    pin("13", [13.0, 12.4, 6.3, 26.0, 24.8], [71.0, 250.0]),
];

pub static SPLIT_PIN: SplitPin = SplitPin {
    about: About {
        id: "split_pin",
        name: "Split pin",
        standard: "ISO 1234",
        group: Group::Pins,
        words: &["cotter", "din 94"],
        source: Source {
            compared: &[
                "fasten.it, data of ISO 1234",
                "fasteners.eu, data of ISO 1234",
            ],
            to_check: &["l"],
        },
    },
};

pub struct SplitPin {
    about: About,
}

fn find(size: &str) -> Result<&'static Row, Refusal> {
    row(ROWS, |r| r.size, size)
}

impl Family for SplitPin {
    fn about(&self) -> &About {
        &self.about
    }

    fn sizes(&self) -> Vec<&'static str> {
        ROWS.iter().map(|r| r.size).collect()
    }

    fn lengths(&self, choice: &Choice) -> Option<Lengths> {
        find(&choice.size).ok().map(|r| lengths::of_split_pin(r.l))
    }

    fn data(&self, choice: &Choice) -> Result<Data, Refusal> {
        let r = find(&choice.size)?;
        let length = choice.length.unwrap_or_default();
        let name = format!(
            "{} {} - {} x {length}",
            self.about.name, self.about.standard, r.size
        );
        let mut data = Data::new(name, strength::material(None), Seat::into(r.hole));
        data.dimensions = vec![
            Dimension::new("d", "Diameter of the shank", r.d),
            Dimension::new("l", "Length", length),
            Dimension::new("a", "Longer leg beyond the other", r.a),
            Dimension::new("b", "Length of the eye", r.b),
            Dimension::new("c", "Width of the eye", r.c),
        ];
        Ok(data)
    }

    /// The eye rests on z = 0; the legs, two half rounds, run down. The eye
    /// is a bent strip as wide as the shank.
    fn shape(&self, choice: &Choice) -> Result<Shape, Refusal> {
        let r = find(&choice.size)?;
        let length = choice.length.unwrap_or_default();
        let wire = 0.4 * r.d;
        let (across, high) = (0.5 * r.c, r.b);
        let round = 0.45 * across.min(high);
        let outside = Outline::rounded(&[
            ([-across, 0.0], round),
            ([across, 0.0], round),
            ([across, high], round),
            ([-across, high], round),
        ]);
        let (inner, small) = (across - wire, round - wire);
        let small = small.max(0.1 * round);
        let inside = Outline::rounded(&[
            ([-inner, wire], small),
            ([inner, wire], small),
            ([inner, high - wire], small),
            ([-inner, high - wire], small),
        ]);
        let flat = 0.35 * r.d;
        let eye = Body::standing(0, outside.around(inside), -flat, flat);
        // A gap of a twentieth, so that the legs are two.
        let (out, gap) = (0.5 * r.d, 0.025 * r.d);
        let far = (out * out - gap * gap).sqrt();
        let leg = |piece: u32, side: f64, long: f64| {
            let half =
                Outline::start(gap * side, -far).arc([0.0, 0.0], side > 0.0, gap * side, far);
            Body::drawn(piece, half, -long, 0.5 * wire)
        };
        let body = eye
            .with(&leg(1, 1.0, length + r.a))?
            .with(&leg(2, -1.0, length))?;
        Ok(Shape::new(body, Vec::new()))
    }
}
