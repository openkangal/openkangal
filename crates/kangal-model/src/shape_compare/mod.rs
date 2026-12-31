// SPDX-License-Identifier: AGPL-3.0-or-later
//! Two shapes of a design compared (docs/design/shape-compare.md): the bodies
//! of two parts, or of all components of two products, matched to each other;
//! what each pair has in common and what only one of them has, which faces
//! changed, and what was moved, added or taken away.
//!
//! It knows nothing of where the two sides come from: revisions of a vault,
//! open documents. `run` compares a pair, `faces` finds the faces that
//! changed, `pairs` which body stands for which, `picture` what is drawn.

mod faces;
mod pairs;
mod picture;
mod run;
#[cfg(test)]
mod tests;

pub use picture::{picture, Picture, View, BOTH, MOVED, NEWER, OLDER, VIEWS};
pub(crate) use run::moved;
pub use run::{compare, same_material};

use crate::build::Shape;
use crate::doc::FeatureId;
use crate::product::ComponentId;
use kangal_kernel::transform::Transform;

/// A volume smaller than this (mm³) is the rounding of two results, no
/// material that was added or taken away.
pub const TRACE: f64 = 1e-6;

/// A body of one side, at its place.
#[derive(Clone, Debug)]
pub struct Body {
    /// The components down to its part; empty in a part.
    pub path: Vec<ComponentId>,
    /// The permanent id of its part.
    pub part: String,
    pub body: FeatureId,
    /// `Pump.1\Flange.2`, or the name of the body in a part.
    pub name: String,
    /// Where it is in the document.
    pub shape: Shape,
    /// From its part to there.
    pub at: Transform,
    pub hidden: bool,
}

/// One of the two that are compared.
#[derive(Clone, Debug, Default)]
pub struct Side {
    /// `Flange A.2`.
    pub title: String,
    pub bodies: Vec<Body>,
    /// What this side does not show as it should be, in words: a document
    /// that was not found, features that failed.
    pub notes: Vec<String>,
}

/// What became of a body from the older to the newer side.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Status {
    Same,
    Changed,
    Moved,
    MovedAndChanged,
    Added,
    Missing,
}

impl Status {
    /// The text key that says so.
    pub fn key(self) -> &'static str {
        match self {
            Status::Same => "shc_same",
            Status::Changed => "shc_changed",
            Status::Moved => "shc_moved",
            Status::MovedAndChanged => "shc_moved_changed",
            Status::Added => "shc_added",
            Status::Missing => "shc_missing",
        }
    }

    pub fn is_moved(self) -> bool {
        matches!(self, Status::Moved | Status::MovedAndChanged)
    }
}

/// Why the material of a pair was not told apart: the changed faces are
/// marked instead.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FacesOnly {
    /// One of them is a mesh, a surface or a curve: it has no exact volume.
    NoSolid,
    /// The boolean operation between the two did not succeed.
    Refused,
    /// It took too long.
    Slow,
}

impl FacesOnly {
    pub fn key(self) -> &'static str {
        match self {
            FacesOnly::NoSolid => "shc_no_solid",
            FacesOnly::Refused => "shc_refused",
            FacesOnly::Slow => "shc_slow",
        }
    }
}

/// The material of a pair told apart, at the place of the newer one.
#[derive(Clone, Debug, Default)]
pub struct Pieces {
    pub only_old: Option<Shape>,
    pub only_new: Option<Shape>,
    pub both: Option<Shape>,
    /// The volumes of the first two, mm³.
    pub removed: f64,
    pub added: f64,
}

/// A body, or a pair of them.
#[derive(Clone, Debug)]
pub struct Row {
    pub name: String,
    pub status: Status,
    /// Each at its own place.
    pub old: Option<Shape>,
    pub new: Option<Shape>,
    /// How far the middle of a moved body went, mm.
    pub shift: f64,
    /// For every face of the two, whether the other has no such face.
    pub changed_old: Vec<bool>,
    pub changed_new: Vec<bool>,
    /// Of a changed pair, unless `faces_only` says why not.
    pub pieces: Option<Pieces>,
    pub faces_only: Option<FacesOnly>,
}

impl Row {
    /// How many faces the newer one has that the older had not, and the other
    /// way round.
    pub fn changed_faces(&self) -> (usize, usize) {
        let count = |all: &[bool]| all.iter().filter(|c| **c).count();
        (count(&self.changed_new), count(&self.changed_old))
    }
}

/// What the comparing of two sides found. What differs comes first.
#[derive(Clone, Debug, Default)]
pub struct Comparison {
    pub old_title: String,
    pub new_title: String,
    pub rows: Vec<Row>,
    /// Bodies left out because they are hidden wherever they are.
    pub hidden: usize,
    /// The notes of the two sides, each with its title.
    pub notes: Vec<String>,
}

impl Comparison {
    pub fn differing(&self) -> usize {
        let rows = self.rows.iter();
        rows.filter(|r| r.status != Status::Same).count()
    }
}
