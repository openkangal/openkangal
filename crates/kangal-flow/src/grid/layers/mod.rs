// SPDX-License-Identifier: AGPL-3.0-or-later
//! Flat cells along the walls.
//!
//! They are not pushed out of the wall in the hope of room. The cubes are cut where a level
//! above the wall is passed instead of the wall itself (`reach.rs` says how high), so what is
//! left closed the way it always did; and the gap below is filled by columns from each piece
//! of that cut down to the nearest points of the wall (`columns.rs`). Where layers have no
//! room the level comes down to the wall, and the cubes reach it as they did before.
//! Design: `docs/design/flow-layers.md`.

mod columns;
mod grown;
mod points;
mod reach;

pub(super) use columns::Columns;
pub(super) use reach::Reach;

use glam::DVec3;

/// Why layers are lower than wanted somewhere, or missing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Why {
    /// Another wall is near: in a corner, in a gap.
    Room,
    /// An inlet or an opening ends the wall.
    Opening,
    /// The wall is thinner than the cells.
    Thin,
    /// The face beside it has none.
    Beside,
    /// Cells of theirs would have been turned over.
    Turned,
}

/// How the layers on one face of the walls came out.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LayeredFace {
    pub face: u32,
    /// m²; of the layers' upper side.
    pub area: f64,
    /// The part of it where they have the height that was asked for, and where they are lower.
    pub full: f64,
    pub lower: f64,
    /// Why not everywhere: the part of the area for each reason.
    pub why: Vec<(Why, f64)>,
}

/// What became of the layers that were asked for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layered {
    /// Flat cells there are.
    pub cells: usize,
    pub faces: Vec<LayeredFace>,
    /// Places without any, and why; at most a hundred.
    pub missing: Vec<(DVec3, Why)>,
    /// The cells did not close with them, so there are none at all.
    pub given_up: bool,
}

/// At most so many places are told.
const PLACES: usize = 100;
/// Of the height asked for, from here on it counts as reached.
const REACHED: f64 = 0.95;

impl Layered {
    /// Counts a piece of a wall whose layers are this part as high as asked for.
    fn count(&mut self, face: u32, at: DVec3, area: f64, part: f64, why: Option<Why>) {
        let own = match self.faces.iter().position(|f| f.face == face) {
            Some(i) => &mut self.faces[i],
            None => {
                self.faces.push(LayeredFace {
                    face,
                    ..LayeredFace::default()
                });
                let last = self.faces.len() - 1;
                &mut self.faces[last]
            }
        };
        own.area += area;
        if part >= REACHED {
            own.full += area;
            return;
        }
        if part > 0.0 {
            own.lower += area;
        }
        let why = why.unwrap_or(Why::Room);
        match own.why.iter_mut().find(|w| w.0 == why) {
            Some(w) => w.1 += area,
            None => own.why.push((why, area)),
        }
        if part <= 0.0 && self.missing.len() < PLACES {
            self.missing.push((at, why));
        }
    }

    /// The sums became parts.
    fn close(&mut self) {
        self.faces.sort_by_key(|f| f.face);
        for f in &mut self.faces {
            let all = f.area.max(f64::MIN_POSITIVE);
            f.full /= all;
            f.lower /= all;
            f.why.iter_mut().for_each(|w| w.1 /= all);
            f.why.sort_by(|a, b| b.1.total_cmp(&a.1));
        }
    }
}

#[cfg(test)]
#[path = "../../grid_layers_tests.rs"]
mod tests;
