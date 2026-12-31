// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rubber grommets: a ring with a groove that snaps into the hole of a panel,
//! for a cable, a hose or a soft mount. No standard gives their sizes; these
//! are usual ones by the hole, and every dimension can be changed.

use super::shank::row;
use crate::family::{About, Choice, Family, Group, Input, Refusal, Source};
use crate::material::NITRILE;
use crate::part::{Data, Dimension, Reach, Seat};
use crate::shape::{Body, Outline, Shape};

/// A size, by its hole; mm.
struct Row {
    size: &'static str,
    hole: f64,
    bore: f64,
    outer: f64,
    height: f64,
}

const fn grommet(size: &'static str, [hole, bore, outer, height]: [f64; 4]) -> Row {
    Row {
        size,
        hole,
        bore,
        outer,
        height,
    }
}

const ROWS: &[Row] = &[
    //             hole  bore outer height
    grommet("5", [5.0, 3.0, 8.0, 6.0]),
    grommet("6", [6.0, 4.0, 9.5, 6.0]),
    grommet("8", [8.0, 5.5, 11.0, 6.0]),
    grommet("10", [10.0, 6.0, 14.0, 7.0]),
    grommet("12", [12.0, 8.0, 16.0, 8.0]),
    grommet("16", [16.0, 11.0, 21.0, 8.0]),
    grommet("20", [20.0, 14.0, 26.0, 8.0]),
    grommet("25", [25.0, 19.0, 31.0, 8.0]),
];

/// The usual panel.
const PANEL: f64 = 1.5;
/// A flange is at least this thick, mm.
const LEAST_FLANGE: f64 = 0.5;

pub static GROMMET: Grommet = Grommet {
    about: About {
        id: "rubber_grommet",
        name: "Rubber grommet",
        standard: "",
        group: Group::Seals,
        words: &["cable", "panel", "bushing", "edge", "damper", "mount"],
        source: Source {
            compared: &[
                "rs-online.com, a set of usual grommets",
                "essentracomponents.com, single sizes",
            ],
            to_check: &["dh", "d1", "D", "H", "t"],
        },
    },
};

pub struct Grommet {
    about: About,
}

struct Chosen {
    hole: f64,
    bore: f64,
    outer: f64,
    height: f64,
    panel: f64,
}

impl Chosen {
    /// The thickness of a flange.
    fn flange(&self) -> f64 {
        0.5 * (self.height - self.panel)
    }
}

fn inputs_of(r: &Row) -> [Input; 5] {
    let input = |key, name, usual| Input {
        key,
        name,
        length: true,
        usual,
    };
    [
        input("hole", "Diameter of the hole", r.hole),
        input("panel", "Thickness of the panel", PANEL),
        input("bore", "Inner diameter", r.bore),
        input("outer", "Outer diameter", r.outer),
        input("height", "Height", r.height),
    ]
}

fn find(size: &str) -> Result<&'static Row, Refusal> {
    row(ROWS, |r| r.size, size)
}

fn chosen(choice: &Choice) -> Result<Chosen, Refusal> {
    let inputs = inputs_of(find(&choice.size)?);
    let [hole, panel, bore, outer, height] = inputs.map(|i| choice.value(&i));
    let c = Chosen {
        hole,
        bore,
        outer,
        height,
        panel,
    };
    if bore <= 0.0 || bore > hole - 0.5 || hole > outer - 0.5 {
        return Err(Refusal::Value(
            "The hole must lie between the inner and the outer diameter",
        ));
    }
    if panel <= 0.0 || c.flange() < LEAST_FLANGE {
        return Err(Refusal::Value("The panel is too thick for this height"));
    }
    Ok(c)
}

impl Family for Grommet {
    fn about(&self) -> &About {
        &self.about
    }

    fn sizes(&self) -> Vec<&'static str> {
        ROWS.iter().map(|r| r.size).collect()
    }

    fn inputs(&self, size: &str) -> Vec<Input> {
        find(size).map_or(Vec::new(), |r| inputs_of(r).to_vec())
    }

    fn data(&self, choice: &Choice) -> Result<Data, Refusal> {
        let c = chosen(choice)?;
        let name = format!(
            "{} - hole {} x {} - {} x {} x {}",
            self.about.name, c.hole, c.panel, c.bore, c.outer, c.height
        );
        let mut data = Data::new(name, NITRILE, Seat::into(c.hole));
        data.dimensions = vec![
            Dimension::new("dh", "Diameter of the hole", c.hole),
            Dimension::new("t", "Thickness of the panel", c.panel),
            Dimension::new("d1", "Inner diameter", c.bore),
            Dimension::new("D", "Outer diameter", c.outer),
            Dimension::new("H", "Height", c.height),
        ];
        data.reach = Reach::Panel("panel");
        Ok(data)
    }

    /// The panel is between z = 0 and below it.
    fn shape(&self, choice: &Choice) -> Result<Shape, Refusal> {
        let c = chosen(choice)?;
        let [bore, neck, outer] = [c.bore, c.hole, c.outer].map(|d| 0.5 * d);
        let (f, t) = (c.flange(), c.panel);
        let e = 0.3 * f.min(outer - neck);
        let ring = Outline::polygon(&[
            [bore, f],
            [outer - e, f],
            [outer, f - e],
            [outer, 0.0],
            [neck, 0.0],
            [neck, -t],
            [outer, -t],
            [outer, e - t - f],
            [outer - e, -t - f],
            [bore, -t - f],
        ]);
        Ok(Shape::new(Body::turned(0, ring)?, Vec::new()))
    }
}
