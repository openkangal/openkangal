// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is known of the two fluids at a time, and where the surface stands.

use super::boxes::Boxes;
use super::case::TwoFluids;
use super::front::{self, Plane};
use super::rims::Rim;
use crate::scheme::Cells;
use glam::DVec3;

/// Below this square of the cosine between the surface and the weight its height over a place
/// is no longer taken along the weight.
const STEEP: f64 = 0.25;

pub(super) struct Room<'a> {
    pub cells: Cells<'a>,
    pub boxes: Boxes,
    pub rims: Vec<Rim>,
    pub case: &'a TwoFluids,
    /// Heights count from here.
    pub zero: DVec3,
}

pub(super) struct State {
    pub time: f64,
    /// Part of each cell that is liquid.
    pub share: Vec<f64>,
    pub planes: Vec<Option<Plane>>,
    pub density: Vec<f64>,
    pub velocity: Vec<DVec3>,
    /// m³/s through the faces, from the first cell to the second.
    pub through: Vec<f64>,
    /// m³/s out through the boundary.
    pub out: Vec<f64>,
    /// The pressure less what weighs on it: `p - density * pull . x`.
    pub pressure: Vec<f64>,
    /// The force of the pressure and the weight on a cell, N/m³, as its faces have it.
    pub force: Vec<DVec3>,
    /// m/s², what pulled last.
    pub pull: DVec3,
    /// By piece of the boundary: the share of liquid in what comes in, what the liquid that
    /// stands behind it adds to the pressure of still gas, Pa, and how much more it presses
    /// the faster the flow goes out, Pa s/m.
    pub enters: Vec<f64>,
    pub stands: Vec<f64>,
    pub resists: Vec<f64>,
    /// Of each pocket of gas its volume, m³, and its pressure, Pa over that around.
    pub shut: Vec<[f64; 2]>,
}

impl Room<'_> {
    pub fn density(&self, share: f64) -> f64 {
        let (l, g) = (self.case.liquid.density, self.case.gas.density);
        g + (l - g) * share
    }

    pub fn planes(&self, share: &[f64], pull: DVec3) -> Vec<Option<Plane>> {
        front::planes(&self.cells, &self.boxes, share, (-pull).try_normalize())
    }

    /// The pull times the place of the surface over or under a point `at` of a cell, given
    /// from its middle.
    pub fn level(&self, plane: Option<&Plane>, cell: usize, at: DVec3, pull: DVec3) -> f64 {
        let here = pull.dot(self.cells.centre[cell] + at - self.zero);
        let (Some(p), Some(down)) = (plane, pull.try_normalize()) else {
            return here;
        };
        let along = p.normal.dot(down);
        let way = -p.before(at) * along / (along * along).max(STEEP);
        let far = self.boxes.size[cell].length();
        here + pull.length() * way.clamp(-far, far)
    }
}

impl State {
    pub fn new(room: &Room, share: Vec<f64>) -> State {
        let pull = room.case.pulls.at(0.0);
        let n = share.len();
        State {
            time: 0.0,
            planes: room.planes(&share, pull),
            density: share.iter().map(|s| room.density(*s)).collect(),
            share,
            velocity: vec![DVec3::ZERO; n],
            through: vec![0.0; room.cells.faces.len()],
            out: vec![0.0; room.cells.bounds.len()],
            pressure: vec![0.0; n],
            force: vec![DVec3::ZERO; n],
            pull,
            enters: room.rims.iter().map(|r| r.liquid()).collect(),
            stands: vec![0.0; room.cells.bounds.len()],
            resists: vec![0.0; room.cells.bounds.len()],
            shut: Vec::new(),
        }
    }

    pub fn fastest(&self) -> f64 {
        let speed = self.velocity.iter().map(|v| v.length());
        speed.fold(0.0, kangal_field::larger)
    }
}
