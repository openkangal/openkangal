// SPDX-License-Identifier: AGPL-3.0-or-later
//! How the part of a gradient that counts (`reach.rs`) answers to a small change of the values
//! around its cell. In a turbulent flow that part is below 1 in many cells, so an adjoint has to
//! follow it. One face, one neighbour and the fastest of them decide it; which ones they are
//! is held, as the larger of two numbers has the slope of that number.

use super::edges::{Edges, Meets};
use super::reach::{Reach, ENOUGH, LITTLE};
use super::state::State;
use crate::scheme::Cells;
use glam::{DMat3, DVec3};

/// Where a value stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Near {
    Cell(u32),
    Bound(u32),
}

/// The part in one cell.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Lead {
    /// The face that decides, and whether the cell is its second.
    pub face: u32,
    pub second: bool,
    /// How the part changes with what the gradient says at that face.
    pub on: DVec3,
    /// With the values around the cell and in it.
    pub with: [(Near, DVec3); 4],
}

/// The values around a cell, each with its place; what a step by the gradient gives; the
/// difference below which all is left, over the largest value `size`.
struct Around<'a> {
    cells: &'a Cells<'a>,
    cell: usize,
    own: DVec3,
    near: Vec<(Near, DVec3)>,
    further: f64,
    little: f64,
    size: Size,
}

/// What `little` is a part of.
enum Size {
    /// The largest value.
    Value,
    /// The largest difference to the cell.
    Change,
}

impl Around<'_> {
    fn lead(&self, on: impl Fn(DVec3) -> DVec3) -> Option<Lead> {
        let own = Near::Cell(self.cell as u32);
        let sized = |v: DVec3| match self.size {
            Size::Value => v,
            Size::Change => v - self.own,
        };
        let start = match self.size {
            Size::Value => (own, self.own),
            Size::Change => (own, DVec3::ZERO),
        };
        let (at, largest) = (self.near.iter()).fold(start, |m, (at, v)| {
            let v = sized(*v);
            if v.length() > m.1.length() {
                (*at, v)
            } else {
                m
            }
        });
        let little = (self.little * largest.length()).powi(2) + f64::MIN_POSITIVE;
        let of_face = |(k, second): (usize, bool)| {
            let f = &self.cells.faces[k];
            let on = on(if second { f.end } else { f.start });
            let start = (own, DVec3::ZERO, 0.0);
            let (at, by, found) = (self.near.iter()).fold(start, |m, (at, v)| {
                let d = *v - self.own;
                match d.dot(on) > m.2 {
                    true => (*at, d, d.dot(on)),
                    false => m,
                }
            });
            let long = on.length_squared() + little;
            let fits = (self.further * found + ENOUGH * little) / long;
            (fits, k, second, on, long, at, by)
        };
        let all = self.cells.skin.faces(self.cell).map(of_face);
        let (fits, k, second, on, long, seen, by) = all.min_by(|a, b| a.0.total_cmp(&b.0))?;
        if fits >= ENOUGH {
            return None;
        }
        let bend = 1.0 - 4.0 / 9.0 * fits * fits;
        let found = on * (bend * self.further / long);
        let by_little = bend * (ENOUGH - fits) / long;
        let sized = largest * (2.0 * self.little * self.little * by_little);
        let less = match self.size {
            Size::Value => DVec3::ZERO,
            Size::Change => sized,
        };
        Some(Lead {
            face: k as u32,
            second,
            on: by * (bend * self.further / long) - on * (2.0 * bend * fits / long),
            with: [(seen, found), (own, -found), (at, sized), (own, -less)],
        })
    }
}

/// Of the velocity; `None` where all of the gradient counts.
pub(crate) fn leads(
    cells: &Cells,
    edges: &Edges,
    s: &State,
    turn: &[DMat3],
    reach: Reach,
) -> Vec<Option<Lead>> {
    let of = |i: usize| {
        if reach.at_walls && !at_wall(cells, edges, i) {
            return None;
        }
        let beside = beside(cells, i).map(|c| (Near::Cell(c), s.u[c as usize]));
        let ends = cells.skin.bounds(i);
        let ends = ends.map(|k| (Near::Bound(k as u32), s.u_at[k]));
        let around = Around {
            cells,
            cell: i,
            own: s.u[i],
            near: beside.chain(ends).collect(),
            further: reach.further,
            little: LITTLE,
            size: Size::Value,
        };
        around.lead(|way| turn[i] * way)
    };
    (0..cells.count()).map(of).collect()
}

/// Of the pressure, told along x.
pub(crate) fn pressed_leads(
    cells: &Cells,
    edges: &Edges,
    p: &[f64],
    slope: &[DVec3],
    reach: Reach,
) -> Vec<Option<Lead>> {
    let of = |i: usize| {
        if !at_wall(cells, edges, i) {
            return None;
        }
        let near = beside(cells, i).map(|c| (Near::Cell(c), DVec3::X * p[c as usize]));
        let around = Around {
            cells,
            cell: i,
            own: DVec3::X * p[i],
            near: near.collect(),
            further: reach.further,
            little: reach.little,
            size: Size::Change,
        };
        around.lead(|way| DVec3::X * slope[i].dot(way))
    };
    (0..cells.count()).map(of).collect()
}

fn at_wall(cells: &Cells, edges: &Edges, cell: usize) -> bool {
    let mut ends = cells.skin.bounds(cell);
    ends.any(|k| matches!(edges.meets[k], Meets::Wall(_)))
}

fn beside<'a>(cells: &'a Cells, cell: usize) -> impl Iterator<Item = u32> + 'a {
    cells.skin.faces(cell).map(|(k, second)| {
        let f = &cells.faces[k];
        if second {
            f.from
        } else {
            f.to
        }
    })
}
