// SPDX-License-Identifier: AGPL-3.0-or-later
//! Spacer sleeves: a plain tube a screw goes through, between two plates. No
//! standard gives their sizes; these are the usual ones, cut to any length.

use super::lengths;
use super::shank::row;
use crate::clearance;
use crate::family::{About, Choice, Family, Group, Input, Lengths, Refusal, Source};
use crate::material;
use crate::part::{Data, Dimension, Reach, Seat};
use crate::shape::{Body, Outline, Shape};

/// The screw it is for, its inner and outer diameter; mm.
struct Row {
    size: &'static str,
    d1: f64,
    d2: f64,
}

const fn sleeve(size: &'static str, d1: f64, d2: f64) -> Row {
    Row { size, d1, d2 }
}

const ROWS: &[Row] = &[
    sleeve("M2", 2.2, 4.0),
    sleeve("M2.5", 2.7, 5.0),
    sleeve("M3", 3.2, 6.0),
    sleeve("M4", 4.3, 8.0),
    sleeve("M5", 5.3, 10.0),
    sleeve("M6", 6.4, 12.0),
    sleeve("M8", 8.4, 15.0),
];

pub static SLEEVE: Sleeve = Sleeve {
    about: About {
        id: "spacer_sleeve",
        name: "Spacer sleeve",
        standard: "",
        group: Group::Spacers,
        words: &[
            "spacer",
            "tube",
            "bush",
            "distance",
            "standoff",
            "unthreaded",
        ],
        source: Source {
            compared: &["misumi-ec.com and mcmaster.com, single sizes for M3 to M5"],
            to_check: &["d1", "d2"],
        },
    },
};

pub struct Sleeve {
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
        input("bore", "Inner diameter", r.d1),
        input("outer", "Outer diameter", r.d2),
    ]
}

/// Inner and outer diameter.
fn diameters(choice: &Choice) -> Result<[f64; 2], Refusal> {
    let [d1, d2] = inputs_of(find(&choice.size)?).map(|i| choice.value(&i));
    if d1 <= 0.0 || d2 < d1 + 0.2 {
        return Err(Refusal::Value(
            "The sleeve must be wider outside than inside",
        ));
    }
    Ok([d1, d2])
}

impl Family for Sleeve {
    fn about(&self) -> &About {
        &self.about
    }

    fn sizes(&self) -> Vec<&'static str> {
        ROWS.iter().map(|r| r.size).collect()
    }

    fn lengths(&self, _choice: &Choice) -> Option<Lengths> {
        Some(lengths::of_spacer([1.0, 100.0], 10.0))
    }

    fn classes(&self) -> &'static [&'static str] {
        &[
            "Aluminium",
            "Steel",
            "Stainless steel",
            "Brass",
            "Polyamide",
        ]
    }

    fn inputs(&self, size: &str) -> Vec<Input> {
        find(size).map_or(Vec::new(), |r| inputs_of(r).to_vec())
    }

    fn data(&self, choice: &Choice) -> Result<Data, Refusal> {
        let [d1, d2] = diameters(choice)?;
        let length = choice.length.unwrap_or_default();
        let class = choice.class.as_deref();
        let name = format!(
            "{} for {} - {d1} x {d2} x {length} - {}",
            self.about.name,
            choice.size,
            class.unwrap_or_default()
        );
        // The holes it goes with are those of its screw.
        let screw = clearance::of_thread(&choice.size);
        let [close, medium, loose] = screw.map_or([d1; 3], |s| s.clearance);
        let seat = Seat {
            up_to: loose,
            ..Seat::into(close)
        };
        let mut data = Data::new(name, material::of_class(class), seat);
        data.dimensions = vec![
            Dimension::new("d1", "Inner diameter", d1),
            Dimension::new("d2", "Outer diameter", d2),
            Dimension::new("l", "Length", length),
        ];
        data.hole = Some(medium);
        data.reach = Reach::Gap;
        Ok(data)
    }

    /// It stands on z = 0.
    fn shape(&self, choice: &Choice) -> Result<Shape, Refusal> {
        let [inner, outer] = diameters(choice)?.map(|d| 0.5 * d);
        let length = choice.length.unwrap_or_default();
        let wall = [[inner, 0.0], [outer, 0.0], [outer, length], [inner, length]];
        let tube = Body::turned(0, Outline::polygon(&wall))?;
        Ok(Shape::new(tube, Vec::new()))
    }
}
