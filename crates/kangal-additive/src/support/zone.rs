// SPDX-License-Identifier: AGPL-3.0-or-later
//! The room supports may take: below what hangs, down to the plate or the
//! part, and how far a place in it is from both.

use crate::grid::HALF;
use crate::Grid;
use glam::DVec3;
use kangal_voxel::distance::signed_distance;
use kangal_voxel::{Dense, Smooth, Smoothness};

pub(super) struct Zone<'a> {
    pub grid: &'a Grid,
    /// Signed distances, below 0 inside.
    part: Dense<f32>,
    held: Dense<f32>,
    /// For each cube of the zone the heights where its column ends, and
    /// whether it ends on the plate.
    ends: Vec<Option<Ends>>,
}

#[derive(Clone, Copy)]
struct Ends {
    low: f32,
    high: f32,
    on_plate: bool,
}

/// A place in the zone.
pub(super) struct Room {
    /// To the part above, along the way up.
    pub above: f64,
    /// To what it stands on.
    pub below: f64,
    pub on_plate: bool,
}

impl<'a> Zone<'a> {
    /// `None`: nothing is held.
    pub fn new(grid: &'a Grid) -> Option<Zone<'a>> {
        let frame = grid.frame;
        let own = Dense::new(frame, grid.part.clone());
        // Partly full cubes above belong to it as far as they are empty.
        let held: Vec<f32> = (grid.support.iter())
            .map(|s| if *s > 0.0 { 1.0 } else { 0.0 })
            .collect();
        if held.iter().all(|h| *h == 0.0) {
            return None;
        }
        let held = Dense::new(frame, held);
        let level = |d: &Dense<f32>| signed_distance(d, HALF, Smoothness::Linear);
        let part = level(&own)?;
        // A zone that fills its whole box has no border inside it.
        let deep = Dense::filled(frame, -(frame.cell as f32) * 1e3).ok()?;
        let distance = level(&held).unwrap_or(deep);
        Some(Zone {
            grid,
            part,
            held: distance,
            ends: columns(grid),
        })
    }

    /// The box of the zone in the coordinates of the part.
    pub fn bounds(&self) -> (DVec3, DVec3) {
        let frame = &self.grid.frame;
        let own = self.ends.iter().enumerate().filter(|(_, e)| e.is_some());
        let half = DVec3::splat(0.5 * frame.cell);
        let mut lo = DVec3::INFINITY;
        let mut hi = DVec3::NEG_INFINITY;
        for (e, _) in own {
            let c = frame.centre(frame.cube(e));
            (lo, hi) = (lo.min(c - half), hi.max(c + half));
        }
        let corner = |n: usize| {
            let pick = |a: usize| if n >> a & 1 == 1 { hi[a] } else { lo[a] };
            self.back(DVec3::new(pick(0), pick(1), pick(2)))
        };
        (0..8)
            .map(corner)
            .fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(lo, hi), p| {
                (lo.min(p), hi.max(p))
            })
    }

    /// A point of the printer in the part.
    pub fn back(&self, q: DVec3) -> DVec3 {
        self.grid.back(q + DVec3::Z * self.grid.plate)
    }

    /// How far `q`, in the printer, is outside the part.
    pub fn from_part(&self, q: DVec3) -> f64 {
        Smooth::new(&self.part, Smoothness::Linear).value(q)
    }

    /// How far `q` is outside the zone or its box.
    pub fn outside(&self, q: DVec3) -> f64 {
        let (lo, hi) = self.grid.frame.bounds();
        let own = Smooth::new(&self.held, Smoothness::Linear).value(q);
        let out = (lo - q).max(q - hi);
        own.max(out.max_element())
    }

    /// The place `p` of the part, if it is in a column of the zone.
    pub fn room(&self, p: DVec3) -> Option<Room> {
        self.room_at(self.grid.there(p))
    }

    /// The same for a place in the printer.
    pub fn room_at(&self, q: DVec3) -> Option<Room> {
        let frame = &self.grid.frame;
        let ends = self.ends[frame.index(frame.cube_at(q)?)]?;
        Some(Room {
            above: f64::from(ends.high) - q.z,
            below: q.z - f64::from(ends.low),
            on_plate: ends.on_plate,
        })
    }

    /// The places where the part hangs, highest first.
    pub fn ceilings(&self) -> Vec<DVec3> {
        let frame = &self.grid.frame;
        let layer = self.grid.layer();
        let mut out = Vec::new();
        for (e, ends) in self.ends.iter().enumerate() {
            let Some(ends) = ends else { continue };
            let last = self.ends.get(e + layer).is_none_or(Option::is_none);
            if last {
                let c = frame.centre(frame.cube(e));
                out.push(DVec3::new(c.x, c.y, f64::from(ends.high)));
            }
        }
        out.sort_by(|a, b| b.z.total_cmp(&a.z));
        out
    }
}

fn columns(grid: &Grid) -> Vec<Option<Ends>> {
    let cell = grid.frame.cell as f32;
    let layer = grid.layer();
    let layers = grid.layers();
    let mut out = vec![None; grid.part.len()];
    for column in 0..layer {
        let mut k = 0;
        while k < layers {
            let at = |k: usize| column + k * layer;
            if grid.support[at(k)] == 0.0 {
                k += 1;
                continue;
            }
            let from = k;
            while k < layers && grid.support[at(k)] > 0.0 {
                k += 1;
            }
            // The part reaches into the first and the last cube.
            let on_plate = from == 0;
            let low = match on_plate {
                true => 0.0,
                false => from as f32 + grid.part[at(from)],
            };
            let high = k as f32 - grid.part[at(k - 1)];
            for k in from..k {
                out[at(k)] = Some(Ends {
                    low: low * cell,
                    high: high.max(low) * cell,
                    on_plate,
                });
            }
        }
    }
    out
}
