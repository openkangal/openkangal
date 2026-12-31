// SPDX-License-Identifier: AGPL-3.0-or-later
//! Places of a user pattern that no feature gives: a face filled with copies,
//! or a table of places (docs/design/pattern-copies.md).

use super::Reference;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Places {
    Fill(FillPlaces),
    Table(TablePlaces),
}

/// How the places lie on a filled face.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FillKind {
    #[default]
    Square,
    /// Rows `sqrt(3) / 2` steps apart, every other one moved by half a step.
    Hexagon,
    /// Rings a step apart, their places a step or a little more apart.
    Rings,
}

impl FillKind {
    pub const ALL: [FillKind; 3] = [FillKind::Square, FillKind::Hexagon, FillKind::Rings];
}

/// A planar face filled with copies.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FillPlaces {
    pub face: Option<Reference>,
    #[serde(default)]
    pub kind: FillKind,
    /// mm from one place to the next.
    pub step: f64,
    /// mm that stay free along every edge of the face.
    pub border: f64,
    /// `border` is measured to the middle of the copies, not to their edge.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub to_middle: bool,
    /// Radians the rows are turned in the face.
    #[serde(default)]
    pub angle: f64,
    /// The places are laid evenly about the middle of the face; otherwise one
    /// of them is where the object is.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub centred: bool,
}

impl Default for FillPlaces {
    fn default() -> Self {
        FillPlaces {
            face: None,
            kind: FillKind::Square,
            step: 20.0,
            border: 10.0,
            to_middle: false,
            angle: 0.0,
            centred: false,
        }
    }
}

/// Places from a table with a header: `x` and `y` in the plane, and if wanted
/// `angle`, `name`, `on` and sizes by the names of their parameters.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TablePlaces {
    /// The table itself; the part needs no file.
    pub text: String,
    /// The file it was read from, to read it again when asked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// The plane or planar face `x` and `y` are measured in, from its origin;
    /// absent: the xy plane.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plane: Option<Reference>,
}

impl Places {
    /// The element the places lie on.
    pub fn reference(&self) -> Option<&Reference> {
        match self {
            Places::Fill(f) => f.face.as_ref(),
            Places::Table(t) => t.plane.as_ref(),
        }
    }

    pub fn reference_mut(&mut self) -> &mut Option<Reference> {
        match self {
            Places::Fill(f) => &mut f.face,
            Places::Table(t) => &mut t.plane,
        }
    }
}
