// SPDX-License-Identifier: AGPL-3.0-or-later
//! Circuit boards from files of the Intermediate Data Format, version 3.0
//! (docs/design/boards.md, "Boards from a file"), an open text format, with an
//! own reader after its published description. The board file has the outline,
//! the holes and the places of the parts; the library file, which lies beside
//! it, their outlines, heights and thermal values.

mod read;
mod solids;

pub use read::read;
pub use solids::model;

use glam::DVec2;
use kangal_kernel::profile::Curve2;
use std::collections::HashMap;

/// What was read: a board, parts, or both.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Files {
    pub board: Option<BoardFile>,
    pub library: Library,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BoardFile {
    pub name: String,
    /// mm.
    pub thickness: f64,
    /// The pieces of the outline, of the cutouts and of the holes that are no
    /// part of the wiring.
    pub outline: Vec<Curve2>,
    /// How many holes for pins and vias were left out.
    pub wiring: usize,
    pub placed: Vec<Placed>,
}

/// Where a part stands.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    /// Its geometry and its part number: what the library calls it.
    pub kind: (String, String),
    /// Such as `U7`.
    pub name: String,
    pub at: DVec2,
    /// Off the board, mm.
    pub lifted: f64,
    /// Radians, as the file counts it.
    pub turned: f64,
    /// On the bottom of the board?
    pub below: bool,
}

/// What a library says of a part.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shape {
    pub outline: Vec<Curve2>,
    /// The lowest and the highest corner about its origin, mm.
    pub bounds: [DVec2; 2],
    pub height: f64,
    /// W: in operation, else at most.
    pub power: Option<f64>,
    /// K/W.
    pub to_board: Option<f64>,
    pub to_case: Option<f64>,
}

/// The parts of a library by geometry and part number.
pub type Library = HashMap<(String, String), Shape>;

/// Is `text` such a file?
pub fn is_one(text: &str) -> bool {
    let mut lines = text.lines().map(str::trim);
    let first = lines.find(|l| !l.is_empty() && !l.starts_with('#'));
    first.is_some_and(|l| l.eq_ignore_ascii_case(".HEADER"))
}

/// Where the library file of the board file `name` may lie: beside it.
pub fn library_beside(name: &str) -> Option<String> {
    let (stem, extension) = name.rsplit_once('.')?;
    let other = match extension {
        "emn" => "emp",
        "EMN" => "EMP",
        _ => return None,
    };
    Some(format!("{stem}.{other}"))
}

impl Placed {
    /// Its angle seen from the top of the board. A part on the bottom is first
    /// turned over about its own second axis, then turned in its own axes, which
    /// is the other way seen from the top.
    pub fn seen(&self) -> f64 {
        if self.below {
            -self.turned
        } else {
            self.turned
        }
    }

    /// The middle of a part of `shape` on the board, seen from the top.
    pub fn middle(&self, shape: &Shape) -> DVec2 {
        let mut own = 0.5 * (shape.bounds[0] + shape.bounds[1]);
        if self.below {
            own.x = -own.x;
        }
        self.at + DVec2::from_angle(self.seen()).rotate(own)
    }
}

#[cfg(test)]
pub(super) mod tests;
