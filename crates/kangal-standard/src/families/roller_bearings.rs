// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bearings with rollers: cylindrical (NU), needles in a drawn cup (HK),
//! tapered (302, 320).

use super::bearing_shape::{count_around, Rollers, Tapered};
use super::bearing_tables::{Cylindrical, Needle, Taper, CYLINDRICAL, NEEDLES, TAPERED};
use super::rolling::bearing_data;
use super::shank::row;
use crate::family::{About, Choice, Family, Group, Refusal, Source};
use crate::part::{Data, Dimension, RollingRow};
use crate::shape::{Body, Outline, Shape};

pub static CYLINDRICAL_ROLLER: CylindricalRoller = CylindricalRoller {
    about: About {
        id: "cylindrical_roller_bearing",
        name: "Cylindrical roller bearing",
        standard: "DIN 5412",
        group: Group::Bearings,
        words: &["radial", "iso 15", "rolling", "nu"],
        source: Source {
            compared: &[
                "kinex.sk, dimensions of cylindrical roller bearings",
                "partmatch.io, series NU 2",
            ],
            to_check: &["F", "E"],
        },
    },
};

pub static NEEDLE_CUP: NeedleCup = NeedleCup {
    about: About {
        id: "needle_bearing",
        name: "Drawn cup needle roller bearing",
        standard: "DIN 618",
        group: Group::Bearings,
        words: &["hk", "iso 3245", "rolling", "bush"],
        source: Source {
            compared: &[
                "kinex.sk, dimensions of needle cases",
                "rs-online.com, single sizes",
            ],
            to_check: &["B"],
        },
    },
};

pub static TAPERED_ROLLER: TaperedRoller = TaperedRoller {
    about: About {
        id: "tapered_roller_bearing",
        name: "Tapered roller bearing",
        standard: "DIN 720",
        group: Group::Bearings,
        words: &["conical", "iso 355", "rolling", "axial"],
        source: Source {
            compared: &[
                "kinex.sk, dimensions of tapered roller bearings",
                "nsk.com and timken.com, single sizes",
            ],
            to_check: &[],
        },
    },
};

pub struct CylindricalRoller {
    about: About,
}

pub struct NeedleCup {
    about: About,
}

pub struct TaperedRoller {
    about: About,
}

fn cylindrical(size: &str) -> Result<&'static Cylindrical, Refusal> {
    row(CYLINDRICAL, |r| r.size, size)
}

fn needle(size: &str) -> Result<&'static Needle, Refusal> {
    row(NEEDLES, |r| r.size, size)
}

fn tapered(size: &str) -> Result<&'static Taper, Refusal> {
    row(TAPERED, |r| r.size, size)
}

/// A roller is drawn this much thinner than its room, so that it does not
/// touch the rings.
const DRAWN: f64 = 0.99;
const NEEDLE_DRAWN: f64 = 0.98;

/// The rollers of a cylindrical bearing.
fn rollers_of(r: &Cylindrical) -> RollingRow {
    let [f, e] = r.races.map(|d| 0.5 * d);
    RollingRow {
        element: e - f,
        circle: e + f,
        count: count_around(e + f, DRAWN * (e - f), 1.2),
        angle: 0.0,
        length: Some(0.64 * r.width),
    }
}

/// The wall of a needle cup.
fn wall_of(r: &Needle) -> f64 {
    (0.5 * r.outside - 0.5 * r.inside) / 3.0
}

/// The needles in a cup; they run on the shaft.
fn needles_of(r: &Needle) -> RollingRow {
    let wall = wall_of(r);
    let thick = NEEDLE_DRAWN * 2.0 * wall;
    RollingRow {
        element: 2.0 * wall,
        circle: r.inside + thick,
        count: count_around(r.inside + thick, thick, 1.35),
        angle: 0.0,
        length: Some(0.97 * (r.width - 2.0 * wall)),
    }
}

impl Family for CylindricalRoller {
    fn about(&self) -> &About {
        &self.about
    }

    fn sizes(&self) -> Vec<&'static str> {
        CYLINDRICAL.iter().map(|r| r.size).collect()
    }

    fn rolling_row(&self, size: &str) -> Option<RollingRow> {
        cylindrical(size).ok().map(rollers_of)
    }

    fn data(&self, choice: &Choice) -> Result<Data, Refusal> {
        let r = cylindrical(&choice.size)?;
        let mut data = bearing_data(&self.about, r.size, [r.d, r.outside, r.width]);
        let [f, e] = r.races;
        data.dimensions.extend([
            Dimension::new("F", "Raceway of the inner ring", f),
            Dimension::new("E", "Raceway of the outer ring", e),
        ]);
        Ok(data)
    }

    /// The inner ring is plain, the outer one has a rib on each side.
    fn shape(&self, choice: &Choice) -> Result<Shape, Refusal> {
        let r = cylindrical(&choice.size)?;
        let [f, e] = r.races.map(|d| 0.5 * d);
        let row = rollers_of(r);
        let roller = DRAWN * row.element;
        let (length, w) = (row.length.unwrap_or(r.width), r.width);
        let cut = 0.04 * w;
        let inner = Outline::polygon(&[
            [0.5 * r.d, cut],
            [0.5 * r.d + cut, 0.0],
            [f, 0.0],
            [f, w],
            [0.5 * r.d + cut, w],
            [0.5 * r.d, w - cut],
        ]);
        let (out, rib) = (0.5 * r.outside, e - 0.3 * roller);
        let (low, high) = (0.5 * (w - 1.02 * length), 0.5 * (w + 1.02 * length));
        let outer = Outline::polygon(&[
            [out, cut],
            [out, w - cut],
            [out - cut, w],
            [rib, w],
            [rib, high],
            [e, high],
            [e, low],
            [rib, low],
            [rib, 0.0],
            [out - cut, 0.0],
        ]);
        let rollers = Rollers {
            count: row.count,
            circle: row.circle,
            z: 0.5 * w,
            tilt: 0.0,
            length,
            radii: [0.5 * roller; 2],
        };
        let mut parts = vec![Body::turned(0, inner)?, Body::turned(1, outer)?];
        parts.extend(rollers.bodies(2)?);
        Ok(Shape::new(Body::beside(&parts), Vec::new()))
    }
}

impl Family for NeedleCup {
    fn about(&self) -> &About {
        &self.about
    }

    fn sizes(&self) -> Vec<&'static str> {
        NEEDLES.iter().map(|r| r.size).collect()
    }

    fn rolling_row(&self, size: &str) -> Option<RollingRow> {
        needle(size).ok().map(needles_of)
    }

    fn data(&self, choice: &Choice) -> Result<Data, Refusal> {
        let r = needle(&choice.size)?;
        let sizes = [r.inside, r.outside, r.width];
        Ok(bearing_data(&self.about, r.size, sizes))
    }

    /// A thin cup with a lip at both ends; the shaft runs on the needles.
    fn shape(&self, choice: &Choice) -> Result<Shape, Refusal> {
        let r = needle(&choice.size)?;
        let (under, out, w) = (0.5 * r.inside, 0.5 * r.outside, r.width);
        let (wall, row) = (wall_of(r), needles_of(r));
        let thick = NEEDLE_DRAWN * row.element;
        let lip = under + 0.15 * thick;
        let cup = Outline::polygon(&[
            [out, 0.0],
            [out, w],
            [lip, w],
            [lip, w - wall],
            [out - wall, w - wall],
            [out - wall, wall],
            [lip, wall],
            [lip, 0.0],
        ]);
        let needles = Rollers {
            count: row.count,
            circle: row.circle,
            z: 0.5 * w,
            tilt: 0.0,
            length: row.length.unwrap_or(w),
            radii: [0.5 * thick; 2],
        };
        let mut parts = vec![Body::turned(0, cup)?];
        parts.extend(needles.bodies(1)?);
        Ok(Shape::new(Body::beside(&parts), Vec::new()))
    }
}

impl Family for TaperedRoller {
    fn about(&self) -> &About {
        &self.about
    }

    fn sizes(&self) -> Vec<&'static str> {
        TAPERED.iter().map(|r| r.size).collect()
    }

    fn data(&self, choice: &Choice) -> Result<Data, Refusal> {
        let r = tapered(&choice.size)?;
        let [t, b, c] = r.widths;
        let mut data = bearing_data(&self.about, r.size, [r.d, r.outside, b]);
        data.dimensions.extend([
            Dimension::new("T", "Overall width", t),
            Dimension::new("C", "Width of the outer ring", c),
        ]);
        Ok(data)
    }

    fn shape(&self, choice: &Choice) -> Result<Shape, Refusal> {
        let r = tapered(&choice.size)?;
        let [t, b, c] = r.widths;
        let bearing = Tapered {
            d: r.d,
            outside: r.outside,
            t,
            b,
            c,
            angle: 14f64.to_radians(),
        };
        Ok(Shape::new(bearing.body()?, Vec::new()))
    }
}
