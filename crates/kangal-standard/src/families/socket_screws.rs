// SPDX-License-Identifier: AGPL-3.0-or-later
//! Screws with a hexagon socket: cylindrical head (ISO 4762) and the low one
//! (DIN 7984), countersunk
//! head (ISO 10642), button head (ISO 7380-1).

use super::lengths;
use super::shank::{self, row};
use super::stock::{self, Stock};
use crate::family::{About, Choice, Family, Group, Lengths, Refusal, Source};
use crate::part::{Data, Dimension, Matching, Seat};
use crate::shape::{hexagon_prism, Body, Outline, Shape};
use crate::strength;

/// A size; mm.
struct Row {
    size: &'static str,
    /// Diameter of the head; of a countersunk one that of the sharp cone.
    dk: f64,
    /// Height of the head.
    k: f64,
    /// Socket: width across the flats and depth.
    s: f64,
    t: f64,
    /// Usual lengths.
    l: [f64; 2],
}

const fn head(size: &'static str, [dk, k, s, t]: [f64; 4], l: [f64; 2]) -> Row {
    Row {
        size,
        dk,
        k,
        s,
        t,
        l,
    }
}

const CAPS: &[Row] = &[
    //            dk    k    s    t
    head("M1.6", [3.0, 1.6, 1.5, 0.7], [2.5, 16.0]),
    head("M2", [3.8, 2.0, 1.5, 1.0], [3.0, 20.0]),
    head("M2.5", [4.5, 2.5, 2.0, 1.1], [4.0, 25.0]),
    head("M3", [5.5, 3.0, 2.5, 1.3], [5.0, 30.0]),
    head("M4", [7.0, 4.0, 3.0, 2.0], [6.0, 40.0]),
    head("M5", [8.5, 5.0, 4.0, 2.5], [8.0, 50.0]),
    head("M6", [10.0, 6.0, 5.0, 3.0], [10.0, 60.0]),
    head("M8", [13.0, 8.0, 6.0, 4.0], [12.0, 80.0]),
    head("M10", [16.0, 10.0, 8.0, 5.0], [16.0, 100.0]),
    head("M12", [18.0, 12.0, 10.0, 6.0], [20.0, 120.0]),
    head("M14", [21.0, 14.0, 12.0, 7.0], [25.0, 140.0]),
    head("M16", [24.0, 16.0, 14.0, 8.0], [25.0, 160.0]),
    head("M20", [30.0, 20.0, 17.0, 10.0], [30.0, 200.0]),
    head("M24", [36.0, 24.0, 19.0, 12.0], [40.0, 200.0]),
    head("M30", [45.0, 30.0, 22.0, 15.5], [45.0, 200.0]),
    head("M36", [54.0, 36.0, 27.0, 19.0], [55.0, 200.0]),
    head("M42", [63.0, 42.0, 32.0, 24.0], [60.0, 300.0]),
    head("M48", [72.0, 48.0, 36.0, 28.0], [70.0, 300.0]),
];

/// The head's height follows from the 90 degree cone.
const COUNTERSUNK_HEADS: &[Row] = &[
    head("M3", [6.72, 1.86, 2.0, 1.1], [8.0, 30.0]),
    head("M4", [8.96, 2.48, 2.5, 1.4], [8.0, 40.0]),
    head("M5", [11.2, 3.1, 3.0, 1.75], [8.0, 50.0]),
    head("M6", [13.44, 3.72, 4.0, 2.2], [8.0, 60.0]),
    head("M8", [17.92, 4.96, 5.0, 2.9], [10.0, 80.0]),
    head("M10", [22.4, 6.2, 6.0, 3.5], [12.0, 100.0]),
    head("M12", [26.88, 7.44, 8.0, 4.3], [20.0, 100.0]),
    head("M14", [30.8, 8.4, 10.0, 4.5], [25.0, 100.0]),
    head("M16", [33.6, 8.8, 10.0, 4.8], [30.0, 100.0]),
    head("M20", [40.32, 10.16, 12.0, 5.6], [35.0, 100.0]),
];

const BUTTON_HEADS: &[Row] = &[
    head("M3", [5.7, 1.65, 2.0, 1.04], [6.0, 12.0]),
    head("M4", [7.6, 2.2, 2.5, 1.3], [8.0, 16.0]),
    head("M5", [9.5, 2.75, 3.0, 1.56], [10.0, 30.0]),
    head("M6", [10.5, 3.3, 4.0, 2.08], [10.0, 30.0]),
    head("M8", [14.0, 4.4, 5.0, 2.6], [10.0, 40.0]),
    head("M10", [17.5, 5.5, 6.0, 3.12], [16.0, 40.0]),
    head("M12", [21.0, 6.6, 8.0, 4.16], [16.0, 50.0]),
    head("M16", [28.0, 8.8, 10.0, 5.2], [20.0, 50.0]),
];

const LOW_CAPS: &[Row] = &[
    head("M3", [5.5, 2.0, 2.0, 1.5], [5.0, 20.0]),
    head("M4", [7.0, 2.8, 2.5, 2.3], [6.0, 25.0]),
    head("M5", [8.5, 3.5, 3.0, 2.7], [8.0, 30.0]),
    head("M6", [10.0, 4.0, 4.0, 3.0], [10.0, 40.0]),
    head("M8", [13.0, 5.0, 5.0, 3.8], [12.0, 80.0]),
    head("M10", [16.0, 6.0, 7.0, 4.5], [16.0, 100.0]),
    head("M12", [18.0, 7.0, 8.0, 5.0], [20.0, 100.0]),
    head("M16", [24.0, 9.0, 12.0, 6.5], [30.0, 100.0]),
    head("M20", [30.0, 11.0, 14.0, 7.5], [40.0, 100.0]),
];

#[derive(Clone, Copy, PartialEq)]
enum Head {
    Cylinder,
    LowCylinder,
    Countersunk,
    Button,
}

pub static CAP: SocketScrew = SocketScrew {
    about: About {
        id: "socket_head_screw",
        name: "Socket head cap screw",
        standard: "ISO 4762",
        group: Group::Screws,
        words: &[
            "allen",
            "hexagon socket",
            "din 912",
            "cylinder head",
            "bolt",
        ],
        source: Source {
            compared: &[
                "fasten.it, data of ISO 4762",
                "fasteners.eu, data of ISO 4762",
            ],
            to_check: &["l"],
        },
    },
    rows: CAPS,
    head: Head::Cylinder,
};

pub static LOW_CAP: SocketScrew = SocketScrew {
    about: About {
        id: "low_head_screw",
        name: "Low socket head cap screw",
        standard: "DIN 7984",
        group: Group::Screws,
        words: &["allen", "hexagon socket", "low head", "thin head"],
        source: Source {
            compared: &[
                "aspenfasteners.com, data of DIN 7984",
                "westfieldfasteners.co.uk, data of DIN 7984",
            ],
            to_check: &["k", "s", "t", "l"],
        },
    },
    rows: LOW_CAPS,
    head: Head::LowCylinder,
};

pub static COUNTERSUNK: SocketScrew = SocketScrew {
    about: About {
        id: "countersunk_screw",
        name: "Hexagon socket countersunk head screw",
        standard: "ISO 10642",
        group: Group::Screws,
        words: &["flat head", "allen", "din 7991", "csk"],
        source: Source {
            compared: &["fasten.it, data of ISO 10642"],
            to_check: &["k", "t", "b", "l"],
        },
    },
    rows: COUNTERSUNK_HEADS,
    head: Head::Countersunk,
};

pub static BUTTON: SocketScrew = SocketScrew {
    about: About {
        id: "button_head_screw",
        name: "Hexagon socket button head screw",
        standard: "ISO 7380-1",
        group: Group::Screws,
        words: &["round head", "dome", "allen"],
        source: Source {
            compared: &[
                "fasten.it, data of ISO 7380-1",
                "fasteners.eu, data of ISO 7380",
            ],
            to_check: &["l"],
        },
    },
    rows: BUTTON_HEADS,
    head: Head::Button,
};

pub struct SocketScrew {
    about: About,
    rows: &'static [Row],
    head: Head,
}

impl SocketScrew {
    fn find(&self, size: &str) -> Result<&'static Row, Refusal> {
        row(self.rows, |r| r.size, size)
    }

    /// The lengths sold beyond the standard's.
    fn stock(&self) -> &'static [Stock] {
        match self.head {
            Head::Cylinder => stock::CAPS,
            Head::LowCylinder => stock::LOW_CAPS,
            Head::Countersunk => stock::COUNTERSUNK,
            Head::Button => stock::BUTTONS,
        }
    }

    /// The part of the shank's strength the head carries: low heads are
    /// made for 80 %.
    fn head_share(&self) -> f64 {
        if self.head == Head::Cylinder {
            1.0
        } else {
            0.8
        }
    }

    /// Where the top of the head is: a countersunk one is flush.
    fn top(&self, r: &Row) -> f64 {
        if self.head == Head::Countersunk {
            0.0
        } else {
            r.k
        }
    }
}

/// The diameter a countersunk head really has: the sharp edge is turned off
/// by 7 % of the head above the shank.
fn blunt(r: &Row, d: f64) -> f64 {
    r.dk - 0.14 * (r.dk - d)
}

/// The outline of the head, from the axis at the top to the shank.
fn head_outline(kind: Head, r: &Row, d: f64) -> Outline {
    let (edge, shank) = (0.5 * r.dk, 0.5 * d);
    match kind {
        Head::Cylinder | Head::LowCylinder => {
            let c = 0.1 * d;
            Outline::start(0.0, r.k)
                .line(edge - c, r.k)
                .line(edge, r.k - c)
                .line(edge, 0.0)
                .line(shank, 0.0)
        }
        Head::Countersunk => {
            let out = 0.5 * blunt(r, d);
            Outline::start(0.0, 0.0)
                .line(out, 0.0)
                .line(out, out - edge)
                .line(shank, shank - edge)
        }
        Head::Button => {
            // A dome over a low edge, cut flat around the socket.
            let (low, flat) = (0.06 * d, 0.62 * r.s);
            let up = r.k - low;
            // The centre on the axis, as far from the edge as from the flat.
            let below = (edge * edge - flat * flat - up * up) / (2.0 * up);
            Outline::start(0.0, r.k)
                .line(flat, r.k)
                .arc([0.0, low - below], false, edge, low)
                .line(edge, 0.0)
                .line(shank, 0.0)
        }
    }
}

impl Family for SocketScrew {
    fn about(&self) -> &About {
        &self.about
    }

    fn sizes(&self) -> Vec<&'static str> {
        self.rows.iter().map(|r| r.size).collect()
    }

    fn lengths(&self, choice: &Choice) -> Option<Lengths> {
        let r = self.find(&choice.size).ok()?;
        Some(lengths::of_screw(r.l, self.stock(), r.size))
    }

    fn classes(&self) -> &'static [&'static str] {
        match self.head {
            Head::Cylinder => &["8.8", "10.9", "12.9", "A2-70", "A4-80"],
            Head::LowCylinder => &["8.8", "10.9", "A2-70"],
            _ => &["10.9", "8.8", "12.9", "A2-70"],
        }
    }

    fn data(&self, choice: &Choice) -> Result<Data, Refusal> {
        let (r, size) = (self.find(&choice.size)?, shank::size(choice)?);
        let length = choice.length.unwrap_or_default();
        let class = choice.class.as_deref().unwrap_or_default();
        let seat = Seat::into(size.diameter);
        let name = format!(
            "{} {} - {} x {length} - {class}",
            self.about.name, self.about.standard, r.size
        );
        let threaded = shank::run(size, length, 2.0 * size.diameter + 12.0).length();
        let mut data = Data::new(name, strength::material(Some(class)), seat);
        data.dimensions.extend(shank::thread_dimensions(&size));
        data.dimensions.extend([
            Dimension::new("l", "Length", length),
            Dimension::new("b", "Length of the thread", threaded),
            Dimension::new("dk", "Diameter of the head", r.dk),
            Dimension::new("k", "Height of the head", r.k),
            Dimension::new("s", "Socket across the flats", r.s),
            Dimension::new("t", "Depth of the socket", r.t),
        ]);
        data.thread = Some(shank::thread_data(size));
        let slope = match self.head {
            Head::Countersunk => std::f64::consts::SQRT_2,
            _ => 1.0,
        };
        shank::strengthen(&mut data, choice, r.dk, self.head_share(), slope);
        let nut = data.class.map_or("8", |c| c.nut());
        if self.head != Head::Countersunk {
            let washer = Choice::new("plain_washer", r.size);
            data.matching.push(Matching::Washer(washer));
        }
        let nut = Choice::new("hexagon_nut", r.size).class(nut);
        data.matching.push(Matching::Nut(nut));
        Ok(data)
    }

    fn shape(&self, choice: &Choice) -> Result<Shape, Refusal> {
        let (r, size) = (self.find(&choice.size)?, shank::size(choice)?);
        let length = choice.length.unwrap_or_default();
        let outline = head_outline(self.head, r, size.diameter);
        let turned = Body::turned(0, shank::shank(outline, &size, length))?;
        let top = self.top(r);
        let socket = hexagon_prism(1, r.s, top - r.t, top + 1.0);
        let run = shank::run(size, length, 2.0 * size.diameter + 12.0);
        Ok(Shape::new(turned.without(&socket)?, vec![run]))
    }
}
