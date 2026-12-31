// SPDX-License-Identifier: AGPL-3.0-or-later
//! Hexagon stand-offs that hold two plates apart: a thread inside at both
//! ends, or a stud at one. No standard gives their sizes; these are the usual
//! ones, and width and stud can be changed.

use super::shank::{self, row};
use super::{lengths, tapped};
use crate::family::{About, Choice, Family, Group, Input, Lengths, Refusal, Source};
use crate::material;
use crate::part::{Data, Dimension, Reach, Seat, ThreadRun};
use crate::shape::{hexagon, Body, Outline, Shape};
use crate::thread::ThreadSize;

/// A size; mm.
struct Row {
    size: &'static str,
    /// Width across the flats.
    s: f64,
    /// Length of the stud.
    stud: f64,
    /// Longest thread inside.
    depth: f64,
    /// Usual lengths, and the one taken first.
    l: [f64; 2],
    start: f64,
}

const fn stand_off(size: &'static str, [s, stud, depth]: [f64; 3], l: [f64; 2], start: f64) -> Row {
    Row {
        size,
        s,
        stud,
        depth,
        l,
        start,
    }
}

const ROWS: &[Row] = &[
    //                 s    stud depth
    stand_off("M2", [4.0, 5.0, 6.0], [5.0, 40.0], 10.0),
    stand_off("M2.5", [5.0, 6.0, 10.0], [5.0, 50.0], 20.0),
    stand_off("M3", [5.5, 6.0, 10.0], [5.0, 70.0], 20.0),
    stand_off("M4", [7.0, 8.0, 10.0], [5.0, 100.0], 20.0),
    stand_off("M5", [8.0, 8.0, 10.0], [8.0, 100.0], 20.0),
    stand_off("M6", [10.0, 10.0, 12.0], [10.0, 100.0], 20.0),
];

/// The part of a short stand-off its thread inside takes, beside a stud.
const SHARE: f64 = 0.6;
/// Two holes that would leave less than this between them are one, mm.
const LEAST_WALL: f64 = 1.0;

const SOURCE: Source = Source {
    compared: &[
        "trfastenings.com, usual widths and lengths of threaded spacers",
        "dremec.de, usual studs and depths of thread",
    ],
    to_check: &["b"],
};

pub static FEMALE: StandOff = StandOff {
    about: About {
        id: "stand_off",
        name: "Hexagon stand-off, thread inside at both ends",
        standard: "",
        group: Group::Spacers,
        words: &["standoff", "spacer", "pillar", "female", "distance", "hex"],
        source: SOURCE,
    },
    stud: false,
};

pub static MALE: StandOff = StandOff {
    about: About {
        id: "stand_off_stud",
        name: "Hexagon stand-off with stud",
        standard: "",
        group: Group::Spacers,
        words: &["standoff", "spacer", "pillar", "male", "female", "distance"],
        source: SOURCE,
    },
    stud: true,
};

pub struct StandOff {
    about: About,
    /// A stud at the lower end instead of a thread inside.
    stud: bool,
}

/// One with its values as chosen.
struct Chosen {
    size: ThreadSize,
    across: f64,
    stud: f64,
    length: f64,
    /// Thread inside, from one end.
    depth: f64,
    /// It goes through from end to end.
    through: bool,
}

fn find(size: &str) -> Result<&'static Row, Refusal> {
    row(ROWS, |r| r.size, size)
}

fn across(r: &Row) -> Input {
    Input {
        key: "across",
        name: "Width across the flats",
        length: true,
        usual: r.s,
    }
}

fn stud(r: &Row) -> Input {
    Input {
        key: "stud",
        name: "Length of the stud",
        length: true,
        usual: r.stud,
    }
}

impl StandOff {
    fn chosen(&self, choice: &Choice) -> Result<Chosen, Refusal> {
        let (r, size) = (find(&choice.size)?, shank::size(choice)?);
        let length = choice.length.unwrap_or_default();
        let (across, stud) = (choice.value(&across(r)), choice.value(&stud(r)));
        // The face left inside the chamfer goes around the mouth of the bore.
        if 0.94 * across < 1.04 * size.diameter {
            return Err(Refusal::Value("The hexagon must be wider than the thread"));
        }
        if self.stud && stud < 2.0 * size.pitch {
            return Err(Refusal::Value("The stud must have two turns of thread"));
        }
        let through = !self.stud && 2.0 * tapped::drilled(&size, r.depth) + LEAST_WALL > length;
        let depth = if through {
            r.depth.min(0.5 * length)
        } else if self.stud {
            r.depth.min(SHARE * length)
        } else {
            r.depth
        };
        Ok(Chosen {
            size,
            across,
            stud,
            length,
            depth,
            through,
        })
    }
}

impl Chosen {
    /// The threads inside, each from its end; one where they meet.
    fn threads(&self, stud: bool) -> Vec<ThreadRun> {
        let run = |from: f64, to: f64| ThreadRun {
            size: self.size,
            internal: true,
            from,
            to,
        };
        let (l, b) = (self.length, self.depth);
        if stud {
            let outside = shank::run(self.size, self.stud, self.stud);
            vec![outside, run(l, l - b)]
        } else if self.through && 2.0 * b >= l - 1e-9 {
            vec![run(0.0, l)]
        } else {
            vec![run(0.0, b), run(l, l - b)]
        }
    }
}

impl Family for StandOff {
    fn about(&self) -> &About {
        &self.about
    }

    fn sizes(&self) -> Vec<&'static str> {
        ROWS.iter().map(|r| r.size).collect()
    }

    fn lengths(&self, choice: &Choice) -> Option<Lengths> {
        let r = find(&choice.size).ok()?;
        Some(lengths::of_spacer(r.l, r.start))
    }

    fn classes(&self) -> &'static [&'static str] {
        &["Brass", "Steel", "Stainless steel", "Aluminium"]
    }

    fn inputs(&self, size: &str) -> Vec<Input> {
        let Ok(r) = find(size) else {
            return Vec::new();
        };
        let mut inputs = vec![across(r)];
        inputs.extend(self.stud.then(|| stud(r)));
        inputs
    }

    fn data(&self, choice: &Choice) -> Result<Data, Refusal> {
        let c = self.chosen(choice)?;
        let class = choice.class.as_deref();
        let name = format!(
            "{} - {} x {} - {} across flats - {}",
            self.about.name,
            c.size.name,
            c.length,
            c.across,
            class.unwrap_or_default()
        );
        let seat = Seat::into(c.size.diameter);
        let mut data = Data::new(name, material::of_class(class), seat);
        data.dimensions.extend(shank::thread_dimensions(&c.size));
        data.dimensions.extend([
            Dimension::new("s", "Width across the flats", c.across),
            Dimension::new("l", "Length of the hexagon", c.length),
            Dimension::new("b", "Thread inside, from an end", c.depth),
        ]);
        if self.stud {
            let stud = Dimension::new("b1", "Length of the stud", c.stud);
            data.dimensions.push(stud);
        }
        data.thread = Some(shank::thread_data(c.size));
        data.reach = Reach::Gap;
        Ok(data)
    }

    /// It stands on z = 0; a stud goes down from there.
    fn shape(&self, choice: &Choice) -> Result<Shape, Refusal> {
        let c = self.chosen(choice)?;
        let block = hexagon(1, c.across, [0.0, c.length], true)?;
        let body = if self.stud {
            let top = Outline::start(0.0, 0.0).line(0.5 * c.size.diameter, 0.0);
            let rod = Body::turned(0, shank::shank(top, &c.size, c.stud))?;
            let hole = tapped::blind(3, &c.size, c.length, true, c.depth)?;
            block.with(&rod)?.without(&hole)?
        } else if c.through {
            block.without(&tapped::through(3, &c.size, c.length)?)?
        } else {
            let low = tapped::blind(3, &c.size, 0.0, false, c.depth)?;
            let high = tapped::blind(4, &c.size, c.length, true, c.depth)?;
            block.without(&low)?.without(&high)?
        };
        Ok(Shape::new(body, c.threads(self.stud)))
    }
}
