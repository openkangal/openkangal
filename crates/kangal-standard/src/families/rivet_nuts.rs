// SPDX-License-Identifier: AGPL-3.0-or-later
//! Blind rivet nuts with a flat head and an open end: a thread for thin
//! sheet, set from one side. No standard gives their sizes; these are the
//! usual ones, and hole and flange can be changed. Drawn before setting.

use super::shank::{self, row};
use super::{lengths, tapped};
use crate::clearance;
use crate::family::{About, Choice, Family, Group, Input, Lengths, Refusal, Source};
use crate::material;
use crate::part::{Data, Dimension, Reach, Seat, ThreadRun};
use crate::shape::{Body, Outline, Shape};
use crate::thread::ThreadSize;

/// A length below the flange and the sheet it holds; mm.
type Grip = (f64, [f64; 2]);

/// A size; mm.
struct Row {
    size: &'static str,
    hole: f64,
    /// Diameter and thickness of the flange.
    dk: f64,
    k: f64,
    grips: &'static [Grip],
}

const fn nut(size: &'static str, [hole, dk, k]: [f64; 3], grips: &'static [Grip]) -> Row {
    Row {
        size,
        hole,
        dk,
        k,
        grips,
    }
}

const ROWS: &[Row] = &[
    //          hole dk   k
    nut(
        "M3",
        [5.0, 8.0, 0.8],
        &[(9.0, [0.5, 1.5]), (10.5, [2.0, 3.5])],
    ),
    nut(
        "M4",
        [6.0, 9.0, 1.0],
        &[(9.5, [0.5, 2.0]), (11.0, [2.0, 3.5])],
    ),
    nut(
        "M5",
        [7.0, 10.0, 1.0],
        &[(12.0, [0.5, 2.5]), (15.5, [2.5, 5.0]), (18.0, [5.0, 8.0])],
    ),
    nut(
        "M6",
        [9.0, 13.0, 1.5],
        &[(14.0, [0.5, 3.0]), (18.0, [3.0, 5.5]), (19.5, [5.5, 8.0])],
    ),
    nut(
        "M8",
        [11.0, 16.0, 1.5],
        &[(17.0, [1.0, 3.5]), (19.5, [3.5, 6.0]), (21.5, [5.0, 8.0])],
    ),
    nut(
        "M10",
        [13.0, 19.0, 2.0],
        &[(20.0, [1.0, 4.0]), (22.5, [4.0, 6.5]), (25.5, [6.5, 9.0])],
    ),
    nut(
        "M12",
        [16.0, 23.0, 2.0],
        &[(23.0, [1.0, 4.0]), (26.0, [3.5, 6.0])],
    ),
];

/// How much the body is thinner than its hole.
const PLAY: f64 = 0.1;
/// The part of its length that carries the thread; the rest folds up behind
/// the sheet.
const THREADED: f64 = 0.5;

pub static RIVET_NUT: RivetNut = RivetNut {
    about: About {
        id: "rivet_nut",
        name: "Blind rivet nut, flat head",
        standard: "",
        group: Group::Inserts,
        words: &["rivnut", "nutsert", "sheet", "insert"],
        source: Source {
            compared: &["westfieldfasteners.co.uk, usual sizes of rivet nuts"],
            to_check: &["dh", "dk", "k", "l", "b"],
        },
    },
};

pub struct RivetNut {
    about: About,
}

/// One with its values as chosen.
struct Chosen {
    row: &'static Row,
    size: ThreadSize,
    hole: f64,
    head: f64,
    /// The bore above the thread, which the screw passes.
    wide: f64,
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
        input("head", "Diameter of the flange", r.dk),
    ]
}

fn chosen(choice: &Choice) -> Result<Chosen, Refusal> {
    let (row, size) = (find(&choice.size)?, shank::size(choice)?);
    let [hole, head] = inputs_of(row).map(|i| choice.value(&i));
    let screw = clearance::of_thread(size.name);
    let wide = screw.map_or(1.1 * size.diameter, |s| s.clearance[0]);
    if hole - PLAY < wide + 0.4 {
        return Err(Refusal::Value("The hole is too narrow for this thread"));
    }
    if head < hole + 0.5 {
        return Err(Refusal::Value("The flange must be wider than the hole"));
    }
    Ok(Chosen {
        row,
        size,
        hole,
        head,
        wide,
        length: choice.length.unwrap_or_default(),
    })
}

impl Family for RivetNut {
    fn about(&self) -> &About {
        &self.about
    }

    fn sizes(&self) -> Vec<&'static str> {
        ROWS.iter().map(|r| r.size).collect()
    }

    fn lengths(&self, choice: &Choice) -> Option<Lengths> {
        let grips = find(&choice.size).ok()?.grips;
        let usual: Vec<f64> = grips.iter().map(|g| g.0).collect();
        let listed = lengths::listed(&usual);
        // For thin sheet first.
        Some(Lengths {
            start: listed.least,
            ..listed
        })
    }

    fn classes(&self) -> &'static [&'static str] {
        &["Steel", "Stainless steel", "Aluminium"]
    }

    fn inputs(&self, size: &str) -> Vec<Input> {
        find(size).map_or(Vec::new(), |r| inputs_of(r).to_vec())
    }

    fn data(&self, choice: &Choice) -> Result<Data, Refusal> {
        let c = chosen(choice)?;
        let class = choice.class.as_deref();
        let name = format!(
            "{} - {} x {} - hole {} - {}",
            self.about.name,
            c.size.name,
            c.length,
            c.hole,
            class.unwrap_or_default()
        );
        let mut data = Data::new(name, material::of_class(class), Seat::into(c.hole));
        data.dimensions.extend(shank::thread_dimensions(&c.size));
        data.dimensions.extend([
            Dimension::new("dh", "Diameter of the hole", c.hole),
            Dimension::new("dk", "Diameter of the flange", c.head),
            Dimension::new("k", "Thickness of the flange", c.row.k),
            Dimension::new("l", "Length below the flange", c.length),
            Dimension::new("b", "Length of the thread", THREADED * c.length),
        ]);
        data.thread = Some(shank::thread_data(c.size));
        data.hole = Some(c.hole);
        let listed = c
            .row
            .grips
            .iter()
            .find(|(l, _)| (l - c.length).abs() < 1e-9);
        if let Some((_, grip)) = listed {
            data.reach = Reach::Grip(*grip);
        }
        Ok(data)
    }

    /// The flange presses on z = 0; the thread is at the lower end.
    fn shape(&self, choice: &Choice) -> Result<Shape, Refusal> {
        let c = chosen(choice)?;
        let [bore, _] = tapped::radii(&c.size);
        let (wide, body, head) = (0.5 * c.wide, 0.5 * (c.hole - PLAY), 0.5 * c.head);
        let (k, l) = (c.row.k, c.length);
        let from = -(1.0 - THREADED) * l;
        let wall = Outline::polygon(&[
            [wide, k],
            [head, k],
            [head, 0.0],
            [body, 0.0],
            [body, -l],
            [bore, -l],
            [bore, from],
            [wide, from],
        ]);
        let run = ThreadRun {
            size: c.size,
            internal: true,
            from,
            to: -l,
        };
        Ok(Shape::new(Body::turned(0, wall)?, vec![run]))
    }
}
