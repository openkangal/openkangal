// SPDX-License-Identifier: AGPL-3.0-or-later
//! The board with its parts as a skin for the pictures: the cells of the
//! board and a box for each part.

use super::body::BoardBody;
use crate::analysis::{ItemId, SolvedBody};
use crate::analysis_fields::Skin;
use kangal_boards::{Grid, Rect};

/// What a node of the skin is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum On {
    /// A side (0: the top) and a corner of the cells.
    Board(usize, usize),
    Part(usize),
}

/// A part as it is drawn: its place, its side (0: the top) and its height.
pub(super) struct Drawn {
    pub place: Rect,
    pub side: usize,
    pub height: f64,
}

pub(super) struct Picture {
    pub skin: Skin,
    pub on: Vec<On>,
}

/// The corners of cell `[i, j]` in the order round it.
fn round([i, j]: [usize; 2], row: usize) -> [usize; 4] {
    [[i, j], [i + 1, j], [i + 1, j + 1], [i, j + 1]].map(|[i, j]| j * row + i)
}

impl Picture {
    pub fn of(body: &BoardBody, grid: &Grid, parts: &[Drawn]) -> Picture {
        let mut out = Picture {
            skin: Skin::default(),
            on: Vec::new(),
        };
        let row = grid.count[0] + 1;
        let corners = row * (grid.count[1] + 1);
        let mut nodes = [0, 1].map(|_| vec![None; corners]);
        let heights = [body.top, body.top - body.thickness];
        let mut node = |out: &mut Picture, side: usize, c: usize| -> u32 {
            *nodes[side][c].get_or_insert_with(|| {
                let at = [c % row, c / row];
                let place = [0, 1].map(|k| grid.origin[k] + at[k] as f64 * grid.step[k]);
                out.skin.nodes.push(body.axes.point(place, heights[side]));
                out.on.push(On::Board(side, c));
                out.on.len() as u32 - 1
            })
        };
        let is_on = |i: usize, j: usize| {
            i < grid.count[0] && j < grid.count[1] && grid.inside[grid.number([i, j])]
        };
        for n in grid.cells() {
            let [i, j] = grid.cell(n);
            let c = round([i, j], row);
            let top = c.map(|c| node(&mut out, 0, c));
            let bottom = c.map(|c| node(&mut out, 1, c));
            out.four(top);
            out.four([bottom[0], bottom[3], bottom[2], bottom[1]]);
            let beside = [
                j > 0 && is_on(i, j - 1),
                is_on(i + 1, j),
                is_on(i, j + 1),
                i > 0 && is_on(i - 1, j),
            ];
            for (a, _) in beside.iter().enumerate().filter(|(_, on)| !**on) {
                let b = (a + 1) % 4;
                out.four([bottom[a], bottom[b], top[b], top[a]]);
            }
        }
        for (p, d) in parts.iter().enumerate() {
            out.part(p, d, body, heights);
        }
        out
    }

    /// The nodes and triangles of the board `id`, all of them; none for a
    /// single solid.
    pub fn solved(&self, id: Option<ItemId>) -> Vec<SolvedBody> {
        let own = |body| SolvedBody {
            body,
            nodes: [0, self.skin.nodes.len()],
            skin: [0, self.skin.triangles.len()],
        };
        id.map(own).into_iter().collect()
    }

    /// Two triangles; the corners run anticlockwise seen from outside.
    fn four(&mut self, [a, b, c, d]: [u32; 4]) {
        self.skin.triangles.extend([[a, b, c], [a, c, d]]);
    }

    fn part(&mut self, number: usize, d: &Drawn, body: &BoardBody, heights: [f64; 2]) {
        let foot = heights[d.side];
        let [low, high] = match d.side {
            0 => [foot, foot + d.height],
            _ => [foot - d.height, foot],
        };
        let first = self.on.len() as u32;
        for height in [low, high] {
            for corner in d.place.corners() {
                self.skin.nodes.push(body.axes.point(corner, height));
                self.on.push(On::Part(number));
            }
        }
        let n = |k: u32| first + k;
        self.four([n(4), n(5), n(6), n(7)]);
        self.four([n(0), n(3), n(2), n(1)]);
        for a in 0..4 {
            let b = (a + 1) % 4;
            self.four([n(a), n(b), n(4 + b), n(4 + a)]);
        }
    }
}

/// Values of the cells at their corners: the mean of the cells there.
pub(super) fn at_corners(grid: &Grid, cells: &[f64]) -> Vec<f64> {
    let row = grid.count[0] + 1;
    let mut out = vec![(0.0, 0.0); row * (grid.count[1] + 1)];
    for n in grid.cells() {
        for c in round(grid.cell(n), row) {
            out[c].0 += cells[n];
            out[c].1 += 1.0;
        }
    }
    out.iter()
        .map(|(sum, count)| sum / f64::max(*count, 1.0))
        .collect()
}
