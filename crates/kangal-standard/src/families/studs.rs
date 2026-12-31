// SPDX-License-Identifier: AGPL-3.0-or-later
//! Studs, screwed in about 1.25 times their diameter (DIN 939).

use super::hexagon_screws::thread_length;
use super::lengths;
use super::shank::{self, chamfer, row};
use super::stock;
use crate::family::{About, Choice, Family, Group, Lengths, Refusal, Source};
use crate::part::{Data, Dimension, Matching, Seat, ThreadRun};
use crate::shape::{Body, Outline, Shape};
use crate::strength;

/// A size; mm.
struct Row {
    size: &'static str,
    /// Length screwed in.
    b1: f64,
    /// Usual lengths outside.
    l: [f64; 2],
}

const fn stud(size: &'static str, b1: f64, l: [f64; 2]) -> Row {
    Row { size, b1, l }
}

const ROWS: &[Row] = &[
    stud("M4", 5.0, [20.0, 40.0]),
    stud("M5", 6.5, [22.0, 50.0]),
    stud("M6", 7.5, [25.0, 60.0]),
    stud("M8", 10.0, [30.0, 80.0]),
    stud("M10", 12.0, [35.0, 100.0]),
    stud("M12", 15.0, [40.0, 120.0]),
    stud("M14", 18.0, [45.0, 140.0]),
    stud("M16", 20.0, [50.0, 160.0]),
    stud("M18", 22.0, [55.0, 180.0]),
    stud("M20", 25.0, [60.0, 200.0]),
    stud("M22", 28.0, [65.0, 200.0]),
    stud("M24", 30.0, [70.0, 200.0]),
    stud("M27", 35.0, [80.0, 200.0]),
    stud("M30", 38.0, [85.0, 200.0]),
    stud("M36", 45.0, [100.0, 200.0]),
];

pub static STUD: Stud = Stud {
    about: About {
        id: "stud",
        name: "Stud",
        standard: "DIN 939",
        group: Group::Screws,
        words: &["threaded rod", "stud bolt", "double end"],
        source: Source {
            compared: &[
                "fasten.it, data of DIN 939",
                "fasteners.eu, data of DIN 939",
            ],
            to_check: &["l"],
        },
    },
};

pub struct Stud {
    about: About,
}

fn find(size: &str) -> Result<&'static Row, Refusal> {
    row(ROWS, |r| r.size, size)
}

impl Family for Stud {
    fn about(&self) -> &About {
        &self.about
    }

    fn sizes(&self) -> Vec<&'static str> {
        ROWS.iter().map(|r| r.size).collect()
    }

    fn lengths(&self, choice: &Choice) -> Option<Lengths> {
        let r = find(&choice.size).ok()?;
        Some(lengths::of_screw(r.l, stock::STUDS, r.size))
    }

    fn classes(&self) -> &'static [&'static str] {
        &["8.8", "5.6", "5.8", "10.9", "A2-70"]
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
        let outer = shank::run(size, length, thread_length(size.diameter, length));
        data.dimensions.extend(shank::thread_dimensions(&size));
        data.dimensions.extend([
            Dimension::new("l", "Length outside", length),
            Dimension::new("b1", "Length screwed in", r.b1),
            Dimension::new("b2", "Length of the thread of the nut", outer.length()),
        ]);
        data.thread = Some(shank::thread_data(size));
        let nut = Choice::new("hexagon_nut", r.size);
        // The nut turns; its ring is that of the washer below it.
        shank::strengthen(&mut data, choice, 1.45 * size.diameter, 1.0, 1.0);
        let class = data.class.map_or("8", |c| c.nut());
        data.matching = vec![
            Matching::Washer(Choice::new("plain_washer", r.size)),
            Matching::Nut(nut.class(class)),
        ];
        Ok(data)
    }

    /// z = 0 is the face it is screwed into; the free end is up.
    fn shape(&self, choice: &Choice) -> Result<Shape, Refusal> {
        let (r, size) = (find(&choice.size)?, shank::size(choice)?);
        let length = choice.length.unwrap_or_default();
        let (out, c) = (0.5 * size.diameter, chamfer(&size));
        let outline = Outline::start(0.0, -r.b1)
            .line(out - c, -r.b1)
            .line(out, c - r.b1)
            .line(out, length - c)
            .line(out - c, length)
            .line(0.0, length);
        let free = shank::run(size, length, thread_length(size.diameter, length));
        let threads = vec![
            ThreadRun {
                size,
                internal: false,
                from: -r.b1,
                to: 0.0,
            },
            ThreadRun {
                from: length,
                to: length - free.length(),
                ..free
            },
        ];
        Ok(Shape::new(Body::turned(0, outline)?, threads))
    }
}
