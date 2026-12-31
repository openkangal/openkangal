// SPDX-License-Identifier: AGPL-3.0-or-later
//! Eye bolts to lift by (DIN 580).

use super::shank::{self, row};
use crate::family::{About, Choice, Family, Group, Refusal, Source};
use crate::material::STEEL;
use crate::part::{Data, Dimension, Rating, Seat};
use crate::shape::{circle, Body, Outline, Shape};
use glam::{DVec2, DVec3};
use kangal_kernel::geom::Plane;

/// A size; mm and N.
struct Row {
    size: &'static str,
    /// Diameter of the collar, outside and inside of the eye.
    collar: f64,
    outside: f64,
    inside: f64,
    /// From the seat to the top, and the length of the thread.
    height: f64,
    thread: f64,
    /// Along the axis.
    load: f64,
}

const fn eye(size: &'static str, [collar, outside, inside, height, thread, load]: [f64; 6]) -> Row {
    Row {
        size,
        collar,
        outside,
        inside,
        height,
        thread,
        load,
    }
}

/// The sizes two sheets agree on.
const ROWS: &[Row] = &[
    eye("M8", [20.0, 36.0, 20.0, 36.0, 13.0, 1400.0]),
    eye("M10", [25.0, 45.0, 25.0, 45.0, 17.0, 2300.0]),
    eye("M12", [30.0, 54.0, 30.0, 53.0, 20.5, 3400.0]),
    eye("M16", [35.0, 63.0, 35.0, 62.0, 27.0, 7000.0]),
];

pub static EYE_BOLT: EyeBolt = EyeBolt {
    about: About {
        id: "eye_bolt",
        name: "Eye bolt",
        standard: "DIN 580",
        group: Group::Screws,
        words: &["lifting", "ring", "hoist"],
        source: Source {
            compared: &[
                "ganternorm.com, data of DIN 580",
                "rs-online.com, data of DIN 580: thread and load",
            ],
            to_check: &["d2", "d3", "d4", "h"],
        },
    },
};

pub struct EyeBolt {
    about: About,
}

fn find(size: &str) -> Result<&'static Row, Refusal> {
    row(ROWS, |r| r.size, size)
}

impl Family for EyeBolt {
    fn about(&self) -> &About {
        &self.about
    }

    fn sizes(&self) -> Vec<&'static str> {
        ROWS.iter().map(|r| r.size).collect()
    }

    fn data(&self, choice: &Choice) -> Result<Data, Refusal> {
        let (r, size) = (find(&choice.size)?, shank::size(choice)?);
        let name = format!("{} {} - {}", self.about.name, self.about.standard, r.size);
        let mut data = Data::new(name, STEEL, Seat::into(size.diameter));
        data.dimensions.extend(shank::thread_dimensions(&size));
        data.dimensions.extend([
            Dimension::new("d2", "Diameter of the collar", r.collar),
            Dimension::new("d3", "Outside of the eye", r.outside),
            Dimension::new("d4", "Inside of the eye", r.inside),
            Dimension::new("h", "Height", r.height),
            Dimension::new("l", "Length of the thread", r.thread),
        ]);
        data.thread = Some(shank::thread_data(size));
        data.ratings = vec![Rating {
            name: "Load along the axis (0\u{b0}); pulled sideways it carries far less",
            force: r.load,
            estimated: false,
        }];
        Ok(data)
    }

    /// The eye stands across Y.
    fn shape(&self, choice: &Choice) -> Result<Shape, Refusal> {
        let (r, size) = (find(&choice.size)?, shank::size(choice)?);
        let thick = 0.5 * (r.outside - r.inside);
        let edge = 0.5 * r.collar;
        // The collar goes up into the lower part of the eye.
        let foot = Outline::start(0.0, 0.7 * thick)
            .line(edge, 0.7 * thick)
            .line(edge, 0.0)
            .line(0.5 * size.diameter, 0.0);
        let foot = Body::turned(0, shank::shank(foot, &size, r.thread))?;
        let plane = Plane {
            origin: DVec3::new(0.0, 0.0, r.height - 0.5 * r.outside),
            x: DVec3::X,
            y: DVec3::Y,
        };
        let middle = 0.25 * (r.outside + r.inside);
        let section = circle(DVec2::new(middle, 0.0), 0.5 * thick);
        let ring = Body::revolved(1, section, plane)?;
        let run = shank::run(size, r.thread, r.thread);
        Ok(Shape::new(foot.with(&ring)?, vec![run]))
    }
}
