// SPDX-License-Identifier: AGPL-3.0-or-later
//! Nuts: hexagon (ISO 4032), thin (ISO 4035), locking with a plastic ring
//! (DIN 985), long to join two rods (DIN 6334).

use super::shank::{self, row};
use super::tapped;
use crate::family::{About, Choice, Family, Group, Refusal, Source};
use crate::part::{Data, Dimension, Matching, Seat, ThreadRun};
use crate::shape::{hexagon, Body, Outline, Shape};
use crate::strength;

/// A size; mm.
struct Row {
    size: &'static str,
    /// Height.
    m: f64,
    /// Width across the flats.
    s: f64,
    /// Height of the hexagon; the rest is the collar around the plastic.
    hexagon: f64,
}

const fn nut(size: &'static str, m: f64, s: f64) -> Row {
    Row {
        size,
        m,
        s,
        hexagon: m,
    }
}

const fn collar(size: &'static str, m: f64, s: f64, hexagon: f64) -> Row {
    Row {
        size,
        m,
        s,
        hexagon,
    }
}

const REGULAR_ROWS: &[Row] = &[
    nut("M1.6", 1.3, 3.2),
    nut("M2", 1.6, 4.0),
    nut("M2.5", 2.0, 5.0),
    nut("M3", 2.4, 5.5),
    nut("M4", 3.2, 7.0),
    nut("M5", 4.7, 8.0),
    nut("M6", 5.2, 10.0),
    nut("M8", 6.8, 13.0),
    nut("M10", 8.4, 16.0),
    nut("M12", 10.8, 18.0),
    nut("M14", 12.8, 21.0),
    nut("M16", 14.8, 24.0),
    nut("M18", 15.8, 27.0),
    nut("M20", 18.0, 30.0),
    nut("M22", 19.4, 34.0),
    nut("M24", 21.5, 36.0),
    nut("M27", 23.8, 41.0),
    nut("M30", 25.6, 46.0),
    nut("M33", 28.7, 50.0),
    nut("M36", 31.0, 55.0),
    nut("M42", 34.0, 65.0),
    nut("M48", 38.0, 75.0),
];

const THIN_ROWS: &[Row] = &[
    nut("M3", 1.8, 5.5),
    nut("M4", 2.2, 7.0),
    nut("M5", 2.7, 8.0),
    nut("M6", 3.2, 10.0),
    nut("M8", 4.0, 13.0),
    nut("M10", 5.0, 16.0),
    nut("M12", 6.0, 18.0),
    nut("M14", 7.0, 21.0),
    nut("M16", 8.0, 24.0),
    nut("M18", 9.0, 27.0),
    nut("M20", 10.0, 30.0),
    nut("M22", 11.0, 34.0),
    nut("M24", 12.0, 36.0),
    nut("M27", 13.5, 41.0),
    nut("M30", 15.0, 46.0),
    nut("M33", 16.5, 50.0),
    nut("M36", 18.0, 55.0),
    nut("M42", 21.0, 65.0),
    nut("M48", 24.0, 75.0),
];

const LOCKING_ROWS: &[Row] = &[
    collar("M3", 4.0, 5.5, 2.4),
    collar("M4", 5.0, 7.0, 2.9),
    collar("M5", 5.0, 8.0, 3.2),
    collar("M6", 6.0, 10.0, 4.0),
    collar("M8", 8.0, 13.0, 5.5),
    collar("M10", 10.0, 17.0, 6.5),
    collar("M12", 12.0, 19.0, 8.0),
    collar("M14", 14.0, 22.0, 9.5),
    collar("M16", 16.0, 24.0, 10.5),
    collar("M18", 18.5, 27.0, 13.0),
    collar("M20", 20.0, 30.0, 14.0),
    collar("M22", 22.0, 32.0, 15.0),
    collar("M24", 24.0, 36.0, 15.0),
    collar("M27", 27.0, 41.0, 17.0),
    collar("M30", 30.0, 46.0, 19.0),
    collar("M36", 36.0, 55.0, 25.0),
];

/// Three times as high as the thread is thick.
const COUPLING_ROWS: &[Row] = &[
    nut("M6", 18.0, 10.0),
    nut("M8", 24.0, 13.0),
    nut("M10", 30.0, 17.0),
    nut("M12", 36.0, 19.0),
    nut("M16", 48.0, 24.0),
    nut("M20", 60.0, 30.0),
    nut("M24", 72.0, 36.0),
    nut("M30", 90.0, 46.0),
];

pub static REGULAR: Nut = Nut {
    about: About {
        id: "hexagon_nut",
        name: "Hexagon nut",
        standard: "ISO 4032",
        group: Group::Nuts,
        words: &["hex", "din 934"],
        source: Source {
            compared: &[
                "fasteners.eu, data of ISO 4032",
                "fasten.it, data of ISO 4032",
            ],
            to_check: &[],
        },
    },
    rows: REGULAR_ROWS,
    classes: &["8", "10", "12", "A2-70", "A4-80"],
};

pub static THIN: Nut = Nut {
    about: About {
        id: "thin_nut",
        name: "Hexagon thin nut",
        standard: "ISO 4035",
        group: Group::Nuts,
        words: &["hex", "jam", "half", "lock nut", "din 439"],
        source: Source {
            compared: &[
                "fasteners.eu, data of ISO 4035",
                "fasten.it, data of ISO 4035",
            ],
            to_check: &[],
        },
    },
    rows: THIN_ROWS,
    classes: &["04", "05", "A2-035"],
};

pub static LOCKING: Nut = Nut {
    about: About {
        id: "locking_nut",
        name: "Hexagon locking nut with plastic insert",
        standard: "DIN 985",
        group: Group::Nuts,
        words: &["hex", "self locking", "nylon", "prevailing torque"],
        source: Source {
            compared: &[
                "fasten.it, data of DIN 985",
                "fasteners.eu, data of DIN 985",
            ],
            to_check: &["m"],
        },
    },
    rows: LOCKING_ROWS,
    classes: &["8", "10", "A2-70"],
};

pub static COUPLING: Nut = Nut {
    about: About {
        id: "coupling_nut",
        name: "Hexagon coupling nut",
        standard: "DIN 6334",
        group: Group::Nuts,
        words: &["hex", "long", "high", "connecting", "rod"],
        source: Source {
            compared: &[
                "boellhoff.com, data of DIN 6334",
                "globalfastener.com, data of DIN 6334",
            ],
            to_check: &[],
        },
    },
    rows: COUPLING_ROWS,
    classes: &["8", "10", "A2-70"],
};

pub struct Nut {
    about: About,
    rows: &'static [Row],
    classes: &'static [&'static str],
}

impl Nut {
    fn find(&self, size: &str) -> Result<&'static Row, Refusal> {
        row(self.rows, |r| r.size, size)
    }
}

impl Family for Nut {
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
        data.dimensions.extend(shank::thread_dimensions(&size));
        data.dimensions.push(Dimension::new("h", "Height", r.m));
        if r.hexagon < r.m {
            let m = Dimension::new("m", "Height of the hexagon", r.hexagon);
            data.dimensions.push(m);
        }
        let s = Dimension::new("s", "Width across the flats", r.s);
        data.dimensions.push(s);
        data.thread = Some(shank::thread_data(size));
        let washer = Choice::new("plain_washer", r.size);
        data.matching = vec![Matching::Washer(washer)];
        Ok(data)
    }

    /// The bearing face is z = 0. The bore has the thread's inner diameter,
    /// countersunk at both ends to the outer one.
    fn shape(&self, choice: &Choice) -> Result<Shape, Refusal> {
        let (r, size) = (self.find(&choice.size)?, shank::size(choice)?);
        let block = if r.hexagon < r.m {
            // The collar grows out of the hexagon's chamfered top.
            let wide = 0.5 * 0.9 * r.s;
            let round = Outline::polygon(&[
                [0.0, 0.5 * r.hexagon],
                [wide, 0.5 * r.hexagon],
                [wide, r.m - 0.08 * r.s],
                [wide - 0.08 * r.s, r.m],
                [0.0, r.m],
            ]);
            let collar = Body::turned(4, round)?;
            hexagon(1, r.s, [0.0, r.hexagon], false)?.with(&collar)?
        } else {
            hexagon(1, r.s, [0.0, r.m], true)?
        };
        let run = ThreadRun {
            size,
            internal: true,
            from: 0.0,
            to: r.m,
        };
        let body = block.without(&tapped::through(0, &size, r.m)?)?;
        Ok(Shape::new(body, vec![run]))
    }
}
