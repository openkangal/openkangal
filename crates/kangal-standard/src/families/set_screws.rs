// SPDX-License-Identifier: AGPL-3.0-or-later
//! Set screws with a hexagon socket: flat point (ISO 4026) and cup point
//! (ISO 4029).

use super::lengths;
use super::shank::{self, chamfer, row};
use crate::family::{About, Choice, Family, Group, Lengths, Refusal, Source};
use crate::part::{Data, Dimension, Seat, ThreadRun};
use crate::shape::{hexagon_prism, Body, Outline, Shape};
use crate::strength;

/// A size; mm.
struct Row {
    size: &'static str,
    /// Socket: width across the flats and depth.
    s: f64,
    t: f64,
    /// Diameter of the flat point, and of the edge of the cup.
    flat: f64,
    cup: f64,
    /// Usual lengths.
    l: [f64; 2],
}

const fn set(size: &'static str, [s, t, flat, cup]: [f64; 4], l: [f64; 2]) -> Row {
    Row {
        size,
        s,
        t,
        flat,
        cup,
        l,
    }
}

const ROWS: &[Row] = &[
    //          s    t    flat cup
    set("M3", [1.5, 1.2, 2.0, 1.4], [3.0, 16.0]),
    set("M4", [2.0, 1.5, 2.5, 2.0], [4.0, 20.0]),
    set("M5", [2.5, 2.0, 3.5, 2.5], [5.0, 25.0]),
    set("M6", [3.0, 2.0, 4.0, 3.0], [6.0, 30.0]),
    set("M8", [4.0, 3.0, 5.5, 5.0], [8.0, 40.0]),
    set("M10", [5.0, 4.0, 7.0, 6.0], [10.0, 50.0]),
    set("M12", [6.0, 4.8, 8.5, 8.0], [12.0, 60.0]),
    set("M16", [8.0, 6.4, 12.0, 10.0], [16.0, 60.0]),
    set("M20", [10.0, 8.0, 15.0, 14.0], [20.0, 60.0]),
    set("M24", [12.0, 10.0, 18.0, 16.0], [25.0, 60.0]),
];

pub static FLAT: SetScrew = SetScrew {
    about: About {
        id: "set_screw_flat",
        name: "Hexagon socket set screw with flat point",
        standard: "ISO 4026",
        group: Group::Screws,
        words: &["grub", "headless", "din 913", "allen"],
        source: Source {
            compared: &[
                "fasten.it, data of ISO 4026",
                "fasteners.eu, data of ISO 4026",
            ],
            to_check: &["l"],
        },
    },
    cup: false,
};

pub static CUP: SetScrew = SetScrew {
    about: About {
        id: "set_screw_cup",
        name: "Hexagon socket set screw with cup point",
        standard: "ISO 4029",
        group: Group::Screws,
        words: &["grub", "headless", "din 916", "allen"],
        source: Source {
            compared: &[
                "fasten.it, data of ISO 4029",
                "fasteners.eu, data of ISO 4029",
            ],
            to_check: &["l", "dz"],
        },
    },
    cup: true,
};

pub struct SetScrew {
    about: About,
    cup: bool,
}

fn find(size: &str) -> Result<&'static Row, Refusal> {
    row(ROWS, |r| r.size, size)
}

impl SetScrew {
    fn point(&self, r: &Row) -> Dimension {
        if self.cup {
            Dimension::new("dz", "Diameter of the cup's edge", r.cup)
        } else {
            Dimension::new("dp", "Diameter of the point", r.flat)
        }
    }
}

impl Family for SetScrew {
    fn about(&self) -> &About {
        &self.about
    }

    fn sizes(&self) -> Vec<&'static str> {
        ROWS.iter().map(|r| r.size).collect()
    }

    fn lengths(&self, choice: &Choice) -> Option<Lengths> {
        find(&choice.size)
            .ok()
            .map(|r| lengths::of_screw(r.l, &[], r.size))
    }

    /// Hardened steel, or stainless of half its hardness; neither is meant
    /// for pull, so there is no strength to give.
    fn classes(&self) -> &'static [&'static str] {
        &["45H", "A2-21H"]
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
            Dimension::new("l", "Length", length),
            self.point(r),
            Dimension::new("s", "Socket across the flats", r.s),
            Dimension::new("t", "Depth of the socket", r.t),
        ]);
        data.thread = Some(shank::thread_data(size));
        Ok(data)
    }

    /// The top is flush with z = 0. The cup is a cone of 120 degrees.
    fn shape(&self, choice: &Choice) -> Result<Shape, Refusal> {
        let (r, size) = (find(&choice.size)?, shank::size(choice)?);
        let length = choice.length.unwrap_or_default();
        let (out, c) = (0.5 * size.diameter, chamfer(&size));
        let point = 0.5 * self.point(r).value;
        let end = Outline::start(0.0, 0.0)
            .line(out - c, 0.0)
            .line(out, -c)
            .line(out, out - point - length)
            .line(point, -length);
        let hollow = if self.cup {
            point * 30f64.to_radians().tan()
        } else {
            0.0
        };
        let turned = Body::turned(0, end.line(0.0, hollow - length))?;
        let socket = hexagon_prism(1, r.s, -r.t, 1.0);
        let run = ThreadRun {
            size,
            internal: false,
            from: -length,
            to: 0.0,
        };
        Ok(Shape::new(turned.without(&socket)?, vec![run]))
    }
}
