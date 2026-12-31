// SPDX-License-Identifier: AGPL-3.0-or-later
//! What flies in an impact because a turning body let it go: a piece of a
//! wheel, a tool out of its chuck (docs/design/impact-cases.md, "Let go
//! from a turning body").

use super::impact::of_length_one;
use super::{Piece, Toward};
use serde::{Deserialize, Serialize};

/// Everything that flies turned about this axis until the start. So each
/// place starts with the speed it had there, and goes on turning.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Thrown {
    pub about: Toward,
    /// Another way than along an axis of the part; of any length.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub along: Option<[f64; 3]>,
    /// A point of the axis, mm.
    pub through: [f64; 3],
    /// 1/min, right-handed about its way.
    pub turns: f64,
    /// What flies only then came off: this piece of the body that turned.
    /// The rest of it turns on. Absent: all of the body flies.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub piece: Option<Piece>,
}

impl Thrown {
    pub const USUAL: Thrown = Thrown {
        about: Toward::Z,
        along: None,
        through: [0.0; 3],
        turns: 10_000.0,
        piece: None,
    };

    pub(super) fn is_usable(&self) -> bool {
        let finite = |d: [f64; 3]| d.iter().all(|v| v.is_finite());
        let way = |d: [f64; 3]| finite(d) && d != [0.0; 3];
        self.turns.is_finite()
            && self.turns != 0.0
            && finite(self.through)
            && self.along.is_none_or(way)
            && self.piece.is_none_or(|p| p.is_usable())
    }

    pub(super) fn stamp(&self) -> String {
        let own = format!(
            "thrown {:?} {:?} {:?} {} ",
            self.about, self.along, self.through, self.turns
        );
        own + &self.piece.map_or_else(String::new, |p| p.stamp())
    }

    /// The way of the axis, of length one.
    pub fn direction(&self) -> [f64; 3] {
        self.along
            .map_or_else(|| self.about.direction(), of_length_one)
    }

    /// The turning as a vector, rad/s.
    pub fn speed(&self) -> [f64; 3] {
        let size = self.turns * std::f64::consts::PI / 30.0;
        self.direction().map(|d| d * size)
    }
}
