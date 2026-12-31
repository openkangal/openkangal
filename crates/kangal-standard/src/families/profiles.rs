// SPDX-License-Identifier: AGPL-3.0-or-later
//! Steel profiles by length: I and H beams, channels, angles, tees, hollow
//! sections, pipes, round, square, hexagon and flat bars.

use super::profile_tables::{Row, Section, *};
use super::shank::row;
use crate::family::{About, Choice, Family, Group, Lengths, Refusal, Source};
use crate::material::STEEL;
use crate::part::{Data, Dimension, Seat};
use crate::shape::{circle, regular_polygon, Body, Outline, Shape};
use glam::DVec2;
use kangal_kernel::profile::Region;

const fn about(
    id: &'static str,
    name: &'static str,
    standard: &'static str,
    words: &'static [&'static str],
    source: Source,
) -> About {
    About {
        id,
        name,
        standard,
        group: Group::Profiles,
        words,
        source,
    }
}

const BEAMS: Source = Source {
    compared: &[
        "wermac.org, tables of beams",
        "eurocodeapplied.com and engineeringtoolbox.com, sizes, areas and masses",
    ],
    to_check: &[],
};

/// As [`BEAMS`], but the root radii of the wide beams follow from the
/// published masses alone.
const WIDE_BEAMS: Source = Source {
    compared: BEAMS.compared,
    to_check: &["r"],
};

const HOLLOW: Source = Source {
    compared: &["lefinsteel.net, table of EN 10219"],
    to_check: &["r"],
};

const BARS: Source = Source {
    compared: &["common trade sizes"],
    to_check: &["d", "b", "t"],
};

const COMMON_BARS: Source = Source {
    compared: BARS.compared,
    to_check: &["s"],
};

pub static PROFILES: [Profile; 15] = [
    Profile {
        about: about(
            "beam_ipe",
            "I beam IPE",
            "EN 10365",
            &["profile", "steel", "section", "narrow"],
            BEAMS,
        ),
        rows: IPE,
    },
    Profile {
        about: about(
            "beam_hea",
            "H beam HEA",
            "EN 10365",
            &["profile", "steel", "section", "wide", "light", "ipbl"],
            WIDE_BEAMS,
        ),
        rows: HEA,
    },
    Profile {
        about: about(
            "beam_heb",
            "H beam HEB",
            "EN 10365",
            &["profile", "steel", "section", "wide", "ipb"],
            WIDE_BEAMS,
        ),
        rows: HEB,
    },
    Profile {
        about: about(
            "channel_upn",
            "Channel UPN",
            "EN 10365",
            &["profile", "steel", "section", "unp", "u beam"],
            BEAMS,
        ),
        rows: UPN,
    },
    Profile {
        about: about(
            "angle_equal",
            "Equal angle",
            "EN 10056-1",
            &["profile", "steel", "section", "l"],
            Source {
                compared: &[
                    "wermac.org, table of equal angles",
                    "engineeringtoolbox.com, areas of equal angles",
                ],
                to_check: &["r1"],
            },
        ),
        rows: ANGLES,
    },
    Profile {
        about: about(
            "tee_equal",
            "Tee",
            "EN 10055",
            &["profile", "steel", "section", "t"],
            Source {
                compared: &["wermac.org, table of tees"],
                to_check: &["h", "b", "t", "r1"],
            },
        ),
        rows: TEES,
    },
    Profile {
        about: about(
            "tube_square",
            "Square hollow section",
            "EN 10219-2",
            &["profile", "steel", "tube", "shs", "box"],
            HOLLOW,
        ),
        rows: SQUARE,
    },
    Profile {
        about: about(
            "tube_rectangular",
            "Rectangular hollow section",
            "EN 10219-2",
            &["profile", "steel", "tube", "rhs", "box"],
            HOLLOW,
        ),
        rows: RECTANGULAR,
    },
    Profile {
        about: about(
            "tube_round",
            "Round hollow section",
            "EN 10219-2",
            &["profile", "steel", "tube", "pipe", "chs"],
            BARS,
        ),
        rows: ROUND_TUBES,
    },
    Profile {
        about: about(
            "bar_round",
            "Round bar",
            "EN 10060",
            &["profile", "steel", "rod"],
            BARS,
        ),
        rows: ROUND_BARS,
    },
    Profile {
        about: about(
            "bar_flat",
            "Flat bar",
            "EN 10058",
            &["profile", "steel", "strip"],
            BARS,
        ),
        rows: FLAT_BARS,
    },
    Profile {
        about: about(
            "angle_unequal",
            "Unequal angle",
            "EN 10056-1",
            &["profile", "steel", "section", "l"],
            Source {
                compared: &[
                    "Hashemite University, tables of structural profiles",
                    "the areas and middles worked out from the dimensions",
                ],
                to_check: &[],
            },
        ),
        rows: UNEQUAL_ANGLES,
    },
    Profile {
        about: about(
            "pipe_schedule_40",
            "Steel pipe, schedule 40",
            "ASME B36.10M",
            &["profile", "steel", "tube", "nps", "american", "inch"],
            Source {
                compared: &[
                    "wikipedia.org, Nominal Pipe Size",
                    "mfe-is.com, chart of pipe schedules",
                ],
                to_check: &[],
            },
        ),
        rows: PIPES,
    },
    Profile {
        about: about(
            "bar_square",
            "Square bar",
            "EN 10059",
            &["profile", "steel", "rod"],
            COMMON_BARS,
        ),
        rows: SQUARE_BARS,
    },
    Profile {
        about: about(
            "bar_hexagon",
            "Hexagon bar",
            "EN 10061",
            &["profile", "steel", "rod", "six"],
            COMMON_BARS,
        ),
        rows: HEXAGON_BARS,
    },
];

pub struct Profile {
    about: About,
    rows: &'static [Row],
}

impl Profile {
    fn find(&self, size: &str) -> Result<&'static Row, Refusal> {
        row(self.rows, |r| r.size, size)
    }
}

/// The section of `size` of the steel profile `family`, in (x, y) with its
/// height along y and its middle at the origin; `None`: there is no such.
pub fn section(family: &str, size: &str) -> Option<Region> {
    let profile = PROFILES.iter().find(|p| p.about.id == family)?;
    Some(region(&profile.find(size).ok()?.section))
}

/// The steel profiles there are: id, name and sizes.
pub fn sections() -> impl Iterator<Item = (&'static str, &'static str, Vec<&'static str>)> {
    PROFILES.iter().map(|p| {
        let sizes = p.rows.iter().map(|r| r.size).collect();
        (p.about.id, p.about.name, sizes)
    })
}

/// The dimensions of a section, as symbol, name and value.
fn dimensions(section: &Section) -> Vec<Dimension> {
    let new = Dimension::new;
    let [h, b] = [("h", "Height"), ("b", "Width")];
    let size = |[hv, bv]: [f64; 2]| [new(h.0, h.1, hv), new(b.0, b.1, bv)];
    let mut all = Vec::new();
    match *section {
        Section::Beam { h, b, tw, tf, r } => {
            all.extend(size([h, b]));
            all.push(new("tw", "Thickness of the web", tw));
            all.push(new("tf", "Thickness of the flanges", tf));
            all.push(new("r", "Radius at the web", r));
        }
        Section::Channel { h, b, tw, tf } => {
            all.extend(size([h, b]));
            all.push(new("tw", "Thickness of the web", tw));
            all.push(new("tf", "Middle thickness of the flanges", tf));
        }
        Section::Angle { a, t, r } | Section::Tee { a, t, r } => {
            all.extend(size([a, a]));
            all.push(new("t", "Thickness", t));
            all.push(new("r1", "Radius of the inner corner", r));
        }
        Section::Unequal { a, b, t, r } => {
            all.extend(size([a, b]));
            all.push(new("t", "Thickness", t));
            all.push(new("r1", "Radius of the inner corner", r));
        }
        Section::Square { s } => all.push(new("s", "Width", s)),
        Section::Hexagon { s } => all.push(new("s", "Width across the flats", s)),
        Section::Box { h, b, t } => {
            all.extend(size([h, b]));
            all.push(new("t", "Thickness of the wall", t));
            all.push(new("r", "Outer radius of the corners", 2.0 * t));
        }
        Section::Tube { d, t } => {
            all.push(new("d", "Outer diameter", d));
            all.push(new("t", "Thickness of the wall", t));
        }
        Section::Round { d } => all.push(new("d", "Diameter", d)),
        Section::Flat { b, t } => {
            all.push(new("b", "Width", b));
            all.push(new("t", "Thickness", t));
        }
    }
    all
}

/// The section in (x, y), its height along Y, the middle of its rectangle
/// at the origin.
fn region(section: &Section) -> Region {
    match *section {
        Section::Beam { h, b, tw, tf, r } => beam(0.5 * h, 0.5 * b, 0.5 * tw, tf, r),
        Section::Channel { h, b, tw, tf } => channel(0.5 * h, b, tw, tf),
        Section::Angle { a, t, r } => angle([a, a], t, r),
        Section::Unequal { a, b, t, r } => angle([a, b], t, r),
        Section::Tee { a, t, r } => {
            let (o, half) = (0.5 * a, 0.5 * t);
            let (toe, foot) = (0.5 * r, 0.25 * r);
            Outline::rounded(&[
                ([half, -o], foot),
                ([half, o - t], r),
                ([o, o - t], toe),
                ([o, o], 0.0),
                ([-o, o], 0.0),
                ([-o, o - t], toe),
                ([-half, o - t], r),
                ([-half, -o], foot),
            ])
            .region()
        }
        Section::Box { h, b, t } => {
            let outside = rectangle(0.5 * b, 0.5 * h, 2.0 * t);
            outside.around(rectangle(0.5 * b - t, 0.5 * h - t, t))
        }
        Section::Tube { d, t } => {
            let mut region = circle(DVec2::ZERO, 0.5 * d);
            let mut hole = circle(DVec2::ZERO, 0.5 * d - t).outer.reversed();
            hole.src = vec![1];
            region.holes.push(hole);
            region
        }
        Section::Round { d } => circle(DVec2::ZERO, 0.5 * d),
        Section::Flat { b, t } => rectangle(0.5 * b, 0.5 * t, 0.0).region(),
        Section::Square { s } => rectangle(0.5 * s, 0.5 * s, 0.0).region(),
        Section::Hexagon { s } => regular_polygon(6, s).region(),
    }
}

/// An angle `h` high and `b` wide, its toes half as round as its corner.
fn angle([h, b]: [f64; 2], t: f64, r: f64) -> Region {
    let (x, y, toe) = (-0.5 * b, -0.5 * h, 0.5 * r);
    Outline::rounded(&[
        ([x, y], 0.0),
        ([x + b, y], 0.0),
        ([x + b, y + t], toe),
        ([x + t, y + t], r),
        ([x + t, y + h], toe),
        ([x, y + h], 0.0),
    ])
    .region()
}

fn rectangle(x: f64, y: f64, r: f64) -> Outline {
    Outline::rounded(&[([x, y], r), ([-x, y], r), ([-x, -y], r), ([x, -y], r)])
}

/// An I or H beam by its half height, half width and half web.
fn beam(h: f64, b: f64, w: f64, tf: f64, r: f64) -> Region {
    let y = h - tf;
    Outline::rounded(&[
        ([b, -h], 0.0),
        ([b, -y], 0.0),
        ([w, -y], r),
        ([w, y], r),
        ([b, y], 0.0),
        ([b, h], 0.0),
        ([-b, h], 0.0),
        ([-b, y], 0.0),
        ([-w, y], r),
        ([-w, -y], r),
        ([-b, -y], 0.0),
        ([-b, -h], 0.0),
    ])
    .region()
}

/// A channel with its back at x = -b/2. The flanges thin out by 8 % (5 %
/// from 320 mm of height on); `tf` is their thickness in the middle, on the
/// high ones in the middle of the free part.
fn channel(h: f64, b: f64, tw: f64, tf: f64) -> Region {
    let (slope, middle) = if h <= 150.0 {
        (0.08, 0.5 * b)
    } else {
        (0.05, 0.5 * (b + tw))
    };
    let inner = |x: f64| h - (tf + slope * (middle - x));
    let (r1, r2) = (tf, 0.5 * tf);
    let o = -0.5 * b;
    Outline::rounded(&[
        ([o, -h], 0.0),
        ([o + b, -h], 0.0),
        ([o + b, -inner(b)], r2),
        ([o + tw, -inner(tw)], r1),
        ([o + tw, inner(tw)], r1),
        ([o + b, inner(b)], r2),
        ([o + b, h], 0.0),
        ([o, h], 0.0),
    ])
    .region()
}

impl Family for Profile {
    fn about(&self) -> &About {
        &self.about
    }

    fn sizes(&self) -> Vec<&'static str> {
        self.rows.iter().map(|r| r.size).collect()
    }

    fn lengths(&self, _choice: &Choice) -> Option<Lengths> {
        Some(Lengths {
            usual: vec![500.0, 1000.0, 2000.0, 3000.0, 6000.0, 12000.0],
            start: 3000.0,
            least: 1.0,
            most: 12000.0,
        })
    }

    fn data(&self, choice: &Choice) -> Result<Data, Refusal> {
        let r = self.find(&choice.size)?;
        let length = choice.length.unwrap_or_default();
        let name = format!(
            "{} {} - {} x {length} - S235JR",
            self.about.name, self.about.standard, r.size
        );
        let mut data = Data::new(name, STEEL, Seat::into(0.0));
        data.dimensions = dimensions(&r.section);
        data.dimensions.push(Dimension::new("L", "Length", length));
        Ok(data)
    }

    fn shape(&self, choice: &Choice) -> Result<Shape, Refusal> {
        let r = self.find(&choice.size)?;
        let length = choice.length.unwrap_or_default();
        let body = Body::plate(0, region(&r.section), 0.0, length);
        Ok(Shape::new(body, Vec::new()))
    }

    fn section(&self, size: &str) -> Result<Option<Region>, Refusal> {
        Ok(Some(region(&self.find(size)?.section)))
    }
}
