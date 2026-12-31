// SPDX-License-Identifier: AGPL-3.0-or-later
//! Round battery cells. The number of a size says its nominal diameter and
//! length; a real can with its sleeve differs by some tenths from make to
//! make, so both can be typed. What such a cell gives is in `kangal-battery`.

use super::shank::row;
use crate::family::{About, Choice, Family, Group, Input, Refusal, Source};
use crate::material::Material;
use crate::part::{Data, Dimension, Seat};
use crate::shape::{Body, Outline, Shape};

struct Row {
    size: &'static str,
    diameter: f64,
    length: f64,
    /// With the mass of a published cell over its volume.
    material: Material,
}

const fn cell(size: &'static str, diameter: f64, length: f64, density: f64) -> Row {
    Row {
        size,
        diameter,
        length,
        material: Material {
            name: "Lithium-ion cell",
            density,
        },
    }
}

const ROWS: &[Row] = &[
    cell("18650", 18.6, 65.2, 2600.0),
    cell("21700", 21.0, 70.0, 2820.0),
    cell("26650", 26.0, 65.0, 2200.0),
];

/// Of the rounded edge between wall and ends.
const EDGE: f64 = 0.8;

pub static ROUND_CELL: RoundCell = RoundCell {
    about: About {
        id: "round_cell",
        name: "Round battery cell",
        standard: "",
        group: Group::Cells,
        words: &["battery", "cell", "lithium", "accumulator", "pack"],
        source: Source {
            compared: &[
                "Batteries 10 (2024) 248 (18650)",
                "J. Electrochem. Soc. 167 (2020) 080534 (21700)",
            ],
            to_check: &["d", "l"],
        },
    },
};

pub struct RoundCell {
    about: About,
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
        input("diameter", "Diameter", r.diameter),
        input("height", "Length", r.length),
    ]
}

/// Diameter and length.
fn measures(choice: &Choice) -> Result<[f64; 2], Refusal> {
    let [d, l] = inputs_of(find(&choice.size)?).map(|i| choice.value(&i));
    if d < 4.0 * EDGE || l < 4.0 * EDGE {
        return Err(Refusal::Value("The cell is too small"));
    }
    Ok([d, l])
}

impl Family for RoundCell {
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
        let [d, l] = measures(choice)?;
        let name = format!("{} {} - {d} x {l}", self.about.name, choice.size);
        let mut data = Data::new(name, find(&choice.size)?.material, Seat::into(d));
        data.dimensions = vec![
            Dimension::new("d", "Diameter", d),
            Dimension::new("l", "Length", l),
        ];
        Ok(data)
    }

    /// It stands on z = 0.
    fn shape(&self, choice: &Choice) -> Result<Shape, Refusal> {
        let [d, l] = measures(choice)?;
        let r = 0.5 * d;
        let half = Outline::rounded(&[
            ([0.0, 0.0], 0.0),
            ([r, 0.0], EDGE),
            ([r, l], EDGE),
            ([0.0, l], 0.0),
        ]);
        Ok(Shape::new(Body::turned(0, half)?, Vec::new()))
    }
}
