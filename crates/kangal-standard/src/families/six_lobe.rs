// SPDX-License-Identifier: AGPL-3.0-or-later
//! Pan head screw with a six-lobe drive (ISO 14583).

use super::lengths;
use super::shank::{self, row};
use crate::family::{About, Choice, Family, Group, Lengths, Refusal, Source};
use crate::part::{Data, Dimension, Matching, Seat};
use crate::shape::{six_lobes, Body, Outline, Shape};
use crate::strength;

/// A size; mm.
struct Row {
    size: &'static str,
    /// Diameter and height of the head.
    dk: f64,
    k: f64,
    /// The number of the drive, and how wide it is over the lobes.
    drive: u32,
    wide: f64,
    /// Usual lengths.
    l: [f64; 2],
}

const fn head(size: &'static str, [dk, k, wide]: [f64; 3], drive: u32, l: [f64; 2]) -> Row {
    Row {
        size,
        dk,
        k,
        drive,
        wide,
        l,
    }
}

const ROWS: &[Row] = &[
    //           dk    k    wide
    head("M4", [8.0, 3.1, 3.95], 20, [5.0, 40.0]),
    head("M5", [9.5, 3.7, 4.5], 25, [6.0, 50.0]),
    head("M6", [12.0, 4.6, 5.6], 30, [8.0, 60.0]),
    head("M8", [16.0, 6.0, 7.95], 45, [10.0, 60.0]),
];

/// The thread of a longer screw.
const THREADED: f64 = 38.0;
/// The part of the head the drive is drawn deep, and the edge below the dome.
const DEEP: f64 = 0.5;
const EDGE: f64 = 0.3;

pub static PAN: SixLobe = SixLobe {
    about: About {
        id: "six_lobe_pan_screw",
        name: "Six-lobe pan head screw",
        standard: "ISO 14583",
        group: Group::Screws,
        words: &["hexalobular", "star", "tx", "round head"],
        source: Source {
            compared: &[
                "fasten.it, data of ISO 14583",
                "westfieldfasteners.co.uk, data of ISO 14583",
            ],
            to_check: &["l", "b", "t"],
        },
    },
};

pub struct SixLobe {
    about: About,
}

fn find(size: &str) -> Result<&'static Row, Refusal> {
    row(ROWS, |r| r.size, size)
}

impl Family for SixLobe {
    fn about(&self) -> &About {
        &self.about
    }

    fn sizes(&self) -> Vec<&'static str> {
        ROWS.iter().map(|r| r.size).collect()
    }

    fn lengths(&self, choice: &Choice) -> Option<Lengths> {
        let r = find(&choice.size).ok()?;
        Some(lengths::of_screw(r.l, &[], r.size))
    }

    fn classes(&self) -> &'static [&'static str] {
        &["8.8", "4.8", "10.9", "A2-70"]
    }

    fn data(&self, choice: &Choice) -> Result<Data, Refusal> {
        let (r, size) = (find(&choice.size)?, shank::size(choice)?);
        let length = choice.length.unwrap_or_default();
        let class = choice.class.as_deref().unwrap_or_default();
        let name = format!(
            "{} {} - {} x {length} - {class}",
            self.about.name, self.about.standard, r.size
        );
        let threaded = shank::run(size, length, THREADED).length();
        let seat = Seat::into(size.diameter);
        let mut data = Data::new(name, strength::material(Some(class)), seat);
        data.dimensions.extend(shank::thread_dimensions(&size));
        data.dimensions.extend([
            Dimension::new("l", "Length", length),
            Dimension::new("b", "Length of the thread", threaded),
            Dimension::new("dk", "Diameter of the head", r.dk),
            Dimension::new("k", "Height of the head", r.k),
            Dimension::other("T", "Size of the drive", f64::from(r.drive), "-"),
            Dimension::new("A", "Drive over the lobes", r.wide),
            Dimension::new("t", "Depth of the drive", DEEP * r.k),
        ]);
        data.thread = Some(shank::thread_data(size));
        // As the other low heads.
        shank::strengthen(&mut data, choice, r.dk, 0.8, 1.0);
        let nut = data.class.map_or("8", |c| c.nut());
        let washer = Choice::new("plain_washer", r.size);
        data.matching.push(Matching::Washer(washer));
        let nut = Choice::new("hexagon_nut", r.size).class(nut);
        data.matching.push(Matching::Nut(nut));
        Ok(data)
    }

    fn shape(&self, choice: &Choice) -> Result<Shape, Refusal> {
        let (r, size) = (find(&choice.size)?, shank::size(choice)?);
        let length = choice.length.unwrap_or_default();
        // A dome over an edge, cut flat around the drive; its centre on the
        // axis is as far from the edge as from the flat.
        let (edge, low, flat) = (0.5 * r.dk, EDGE * r.k, 0.6 * r.wide);
        let up = r.k - low;
        let below = (edge * edge - flat * flat - up * up) / (2.0 * up);
        let outline = Outline::start(0.0, r.k)
            .line(flat, r.k)
            .arc([0.0, low - below], false, edge, low)
            .line(edge, 0.0)
            .line(0.5 * size.diameter, 0.0);
        let turned = Body::turned(0, shank::shank(outline, &size, length))?;
        let drive = six_lobes(1, r.wide, (1.0 - DEEP) * r.k, r.k + 1.0);
        let run = shank::run(size, length, THREADED);
        Ok(Shape::new(turned.without(&drive)?, vec![run]))
    }
}
