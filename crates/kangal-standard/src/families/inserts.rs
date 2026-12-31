// SPDX-License-Identifier: AGPL-3.0-or-later
//! Heat-set threaded inserts: a metal thread melted into a hole of a plastic
//! part. No standard gives their sizes; these are the usual ones, and hole
//! and outer diameter can be changed to those of the insert at hand. The
//! knurls are drawn as plain bands.

use super::shank::{self, row};
use super::{lengths, tapped};
use crate::family::{About, Choice, Family, Group, Input, Lengths, Refusal, Source};
use crate::material;
use crate::part::{Data, Dimension, Reach, Seat, ThreadRun};
use crate::shape::{Body, Outline, Shape};
use crate::thread::ThreadSize;

/// A size; mm.
struct Row {
    size: &'static str,
    hole: f64,
    /// Over the knurls.
    outer: f64,
    /// The boss it needs around it, at least.
    boss: f64,
    /// Usual lengths.
    l: &'static [f64],
}

const fn insert(size: &'static str, [hole, outer, boss]: [f64; 3], l: &'static [f64]) -> Row {
    Row {
        size,
        hole,
        outer,
        boss,
        l,
    }
}

const ROWS: &[Row] = &[
    //             hole outer boss
    insert("M2", [3.2, 3.5, 5.0], &[3.0, 4.0, 5.0]),
    insert("M2.5", [3.7, 4.0, 5.5], &[3.5, 4.0, 5.0, 6.0]),
    insert("M3", [4.0, 4.6, 6.5], &[4.0, 5.0, 6.0]),
    insert("M4", [5.3, 6.0, 8.5], &[5.0, 6.0, 8.0]),
    insert("M5", [6.4, 7.1, 10.0], &[6.0, 8.0, 10.0]),
    insert("M6", [7.6, 8.4, 11.5], &[8.0, 10.0, 12.0]),
    insert("M8", [10.2, 11.1, 15.0], &[10.0, 12.0, 16.0]),
];

/// How much its thin parts are narrower than the hole.
const PLAY: f64 = 0.1;

pub static HEAT_SET: Insert = Insert {
    about: About {
        id: "heat_set_insert",
        name: "Heat-set threaded insert",
        standard: "",
        group: Group::Inserts,
        words: &["plastic", "printed", "melt", "brass", "knurled", "nut"],
        source: Source {
            compared: &[
                "albanycountyfasteners.com, usual sizes of heat-set inserts",
                "accu-components.com and mcmaster.com, holes for M2 to M5",
            ],
            to_check: &["dh", "D", "l", "db"],
        },
    },
};

pub struct Insert {
    about: About,
}

struct Chosen {
    row: &'static Row,
    size: ThreadSize,
    hole: f64,
    outer: f64,
    length: f64,
}

fn find(size: &str) -> Result<&'static Row, Refusal> {
    row(ROWS, |r| r.size, size)
}

fn inputs_of(r: &Row) -> [Input; 2] {
    let input = |key, name, usual| Input {
        key,
        name,
        length: true,
        usual,
    };
    [
        input("hole", "Diameter of the hole", r.hole),
        input("outer", "Outer diameter", r.outer),
    ]
}

fn chosen(choice: &Choice) -> Result<Chosen, Refusal> {
    let (row, size) = (find(&choice.size)?, shank::size(choice)?);
    let [hole, outer] = inputs_of(row).map(|i| choice.value(&i));
    if hole - PLAY < 1.04 * size.diameter + 0.2 {
        return Err(Refusal::Value("The hole is too narrow for this thread"));
    }
    if outer <= hole {
        return Err(Refusal::Value("The insert must be wider than its hole"));
    }
    Ok(Chosen {
        row,
        size,
        hole,
        outer,
        length: choice.length.unwrap_or_default(),
    })
}

impl Family for Insert {
    fn about(&self) -> &About {
        &self.about
    }

    fn sizes(&self) -> Vec<&'static str> {
        ROWS.iter().map(|r| r.size).collect()
    }

    fn lengths(&self, choice: &Choice) -> Option<Lengths> {
        find(&choice.size).ok().map(|r| lengths::listed(r.l))
    }

    fn classes(&self) -> &'static [&'static str] {
        &["Brass", "Stainless steel"]
    }

    fn inputs(&self, size: &str) -> Vec<Input> {
        find(size).map_or(Vec::new(), |r| inputs_of(r).to_vec())
    }

    fn data(&self, choice: &Choice) -> Result<Data, Refusal> {
        let c = chosen(choice)?;
        let class = choice.class.as_deref();
        let name = format!(
            "{} - {} x {} - {} outside - {}",
            self.about.name,
            c.size.name,
            c.length,
            c.outer,
            class.unwrap_or_default()
        );
        let mut data = Data::new(name, material::of_class(class), Seat::into(c.hole));
        data.dimensions.extend(shank::thread_dimensions(&c.size));
        data.dimensions.extend([
            Dimension::new("dh", "Diameter of the hole", c.hole),
            Dimension::new("D", "Outer diameter", c.outer),
            Dimension::new("l", "Length", c.length),
            Dimension::new("db", "Diameter of the boss, at least", c.row.boss),
        ]);
        data.thread = Some(shank::thread_data(c.size));
        data.hole = Some(c.hole);
        data.reach = Reach::Hole;
        Ok(data)
    }

    /// Flush with z = 0, down from there: two bands of knurls with a groove
    /// between them, and a thin end that finds the hole.
    fn shape(&self, choice: &Choice) -> Result<Shape, Refusal> {
        let c = chosen(choice)?;
        let [bore, mouth] = tapped::radii(&c.size);
        let (sink, l) = (mouth - bore, c.length);
        let (wide, thin) = (0.5 * c.outer, 0.5 * (c.hole - PLAY));
        let wall = Outline::polygon(&[
            [mouth, 0.0],
            [wide, 0.0],
            [wide, -0.4 * l],
            [thin, -0.4 * l],
            [thin, -0.55 * l],
            [wide, -0.55 * l],
            [wide, -0.85 * l],
            [thin, -0.85 * l],
            [thin, -l],
            [mouth, -l],
            [bore, sink - l],
            [bore, -sink],
        ]);
        let run = ThreadRun {
            size: c.size,
            internal: true,
            from: 0.0,
            to: -l,
        };
        Ok(Shape::new(Body::turned(0, wall)?, vec![run]))
    }
}
