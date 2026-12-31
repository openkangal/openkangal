// SPDX-License-Identifier: AGPL-3.0-or-later
//! The room around and inside a part in the printer, as cubes: where powder
//! or resin is shut in.
//!
//! The grid stands along the direction up, so that "sideways" and "down" are
//! steps from cube to cube.

use crate::part::Part;
use glam::DVec3;
use kangal_voxel::distance::signed_distance;
use kangal_voxel::parts::parts;
use kangal_voxel::{Dense, Frame, Smoothness};

/// About so many cubes; a finer grid takes longer than a user waits.
const CUBES: f64 = 1.2e6;
/// Cubes in the smallest opening that is looked for, across.
const ACROSS: f64 = 4.0;

/// Room that is shut in.
#[derive(Clone, Debug)]
pub struct Room {
    /// mm³
    pub volume: f64,
    /// A point in its middle parts.
    pub at: DVec3,
    /// Points spread through it.
    pub points: Vec<DVec3>,
}

pub struct Grid {
    /// The axes of the grid in the part.
    axes: [DVec3; 3],
    /// 1 in the material.
    full: Dense<f32>,
}

/// A frame with `up` as its third axis and its first along an axis of the
/// part, so that a part drawn along the axes stands square in it.
pub fn axes(up: DVec3) -> [DVec3; 3] {
    let flat = |d: DVec3| d - up * d.dot(up);
    let all = [DVec3::X, DVec3::Y, DVec3::Z].map(flat);
    let best = all
        .into_iter()
        .fold(DVec3::ZERO, |a, b| match b.length() > a.length() + 1e-9 {
            true => b,
            false => a,
        });
    let x = best.normalize();
    [x, up.cross(x), up]
}

impl Grid {
    /// The cubes of `part` standing along `up`, fine enough for openings of
    /// `opening` where the part is not too large for it. `None`: no grid.
    pub fn new(part: &Part, up: DVec3, opening: f64) -> Option<Grid> {
        let axes = axes(up);
        let turned = |p: DVec3| DVec3::from(axes.map(|a| p.dot(a)));
        let points = part.mesh.tris.iter().flat_map(|t| t.p.map(turned));
        let (lo, hi) = points.fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(lo, hi), p| {
            (lo.min(p), hi.max(p))
        });
        let room = (hi - lo).max(DVec3::splat(1e-6));
        let least = (room.x * room.y * room.z / CUBES).cbrt();
        let cell = least.max(opening / ACROSS);
        let frame = Frame::around(lo, hi, cell, 3).ok()?;
        let mut full = Dense::filled(frame, 0f32).ok()?;
        fill(part, &turned, &frame, full.values_mut());
        Some(Grid { axes, full })
    }

    /// Are the cubes small enough to tell an opening of this size?
    pub fn tells(&self, opening: f64) -> bool {
        2.0 * self.full.frame().cell <= opening
    }

    fn back(&self, p: DVec3) -> DVec3 {
        self.axes[0] * p.x + self.axes[1] * p.y + self.axes[2] * p.z
    }

    /// Room a ball of the diameter `opening` lies in but cannot leave.
    pub fn shut_in(&self, opening: f64) -> Vec<Room> {
        let frame = *self.full.frame();
        let Some(away) = signed_distance(&self.full, 0.5, Smoothness::Linear) else {
            return Vec::new();
        };
        // Half a cube is what the grid cannot tell at each side.
        let r = (0.5 * (opening - frame.cell)).max(0.25 * frame.cell) as f32;
        let fits = parts(&away, |d| d >= r);
        // The grid's own corner is outside: the spare cubes go all round it.
        let outside = fits.of[0];
        let mut rooms = Vec::new();
        for n in 1..=fits.sizes.len() as u32 {
            if n == outside {
                continue;
            }
            let own: Vec<usize> = (0..frame.len()).filter(|i| fits.of[*i] == n).collect();
            let grown = self.grown(&own, (f64::from(r) / frame.cell).ceil() as usize);
            // The place farthest from the walls.
            let deep = |a: &&usize, b: &&usize| away.values()[**a].total_cmp(&away.values()[**b]);
            let middle = own.iter().max_by(deep).copied().unwrap_or_default();
            rooms.push(self.room(&own, grown, middle));
        }
        rooms
    }

    /// How many cubes are in the air within `steps` of `from`.
    fn grown(&self, from: &[usize], steps: usize) -> usize {
        let frame = self.full.frame();
        let mut seen = vec![false; frame.len()];
        from.iter().for_each(|i| seen[*i] = true);
        let (mut edge, mut count) = (from.to_vec(), from.len());
        for _ in 0..steps {
            let mut next = Vec::new();
            for i in edge {
                for n in beside(frame, i) {
                    if !seen[n] && self.full.values()[n] == 0.0 {
                        seen[n] = true;
                        next.push(n);
                    }
                }
            }
            count += next.len();
            edge = next;
        }
        count
    }

    fn room(&self, own: &[usize], cubes: usize, middle: usize) -> Room {
        let frame = self.full.frame();
        let place = |i: usize| self.back(frame.centre(frame.cube(i)));
        let step = (own.len() / 24).max(1);
        Room {
            volume: cubes as f64 * frame.cell_volume(),
            at: place(middle),
            points: own.iter().step_by(step).map(|i| place(*i)).collect(),
        }
    }

    /// Cups larger than `volume`: room that has a way out only through what
    /// lies above it (`upwards`), or only through what lies below.
    pub fn cups(&self, upwards: bool, volume: f64) -> Vec<Room> {
        let frame = *self.full.frame();
        let [nx, ny, nz] = frame.dims;
        let layer = nx * ny;
        let mut free = vec![false; frame.len()];
        let mut stack = Vec::new();
        for step in 0..nz {
            // Layer by layer from the side that may be closed.
            let k = if upwards { step } else { nz - 1 - step };
            let before = match upwards {
                true => k.checked_sub(1),
                false => Some(k + 1).filter(|k| *k < nz),
            };
            for i in 0..layer {
                let at = k * layer + i;
                let border = i % nx == 0 || i % nx == nx - 1 || i < nx || i >= layer - nx;
                let open = border || before.is_none_or(|b| free[b * layer + i]);
                if open && self.full.values()[at] == 0.0 && !free[at] {
                    free[at] = true;
                    stack.push(at);
                }
            }
            while let Some(at) = stack.pop() {
                for n in beside(&frame, at) {
                    if n / layer == k && !free[n] && self.full.values()[n] == 0.0 {
                        free[n] = true;
                        stack.push(n);
                    }
                }
            }
        }
        let held: Vec<bool> = (free.iter().zip(self.full.values()))
            .map(|(free, full)| !free && *full == 0.0)
            .collect();
        let cups = parts(&Dense::new(frame, held), |held| held);
        let least = volume / frame.cell_volume();
        let mut rooms = Vec::new();
        for (n, size) in cups.sizes.iter().enumerate() {
            if (*size as f64) < least.max(8.0) {
                continue;
            }
            let name = n as u32 + 1;
            let own: Vec<usize> = (0..frame.len()).filter(|i| cups.of[*i] == name).collect();
            rooms.push(self.room(&own, *size, own[own.len() / 2]));
        }
        rooms
    }
}

fn beside(frame: &Frame, i: usize) -> impl Iterator<Item = usize> {
    let [nx, ny, nz] = frame.dims;
    let [x, y, z] = frame.cube(i);
    let layer = nx * ny;
    let all = [
        (x > 0).then(|| i - 1),
        (x + 1 < nx).then(|| i + 1),
        (y > 0).then(|| i - nx),
        (y + 1 < ny).then(|| i + nx),
        (z > 0).then(|| i - layer),
        (z + 1 < nz).then(|| i + layer),
    ];
    all.into_iter().flatten()
}

/// Marks the cubes whose middle is in the material: up every column the skin
/// is crossed inwards and outwards in turn.
fn fill(part: &Part, turned: &impl Fn(DVec3) -> DVec3, frame: &Frame, full: &mut [f32]) {
    let [nx, ny, nz] = frame.dims;
    let mut columns: Vec<Vec<(f64, i32)>> = vec![Vec::new(); nx * ny];
    // A little beside the middles, so that no column runs along an edge.
    let shift = DVec3::new(3.17e-4, 7.31e-4, 0.0);
    for t in &part.mesh.tris {
        let [a, b, c] = t.p.map(|p| frame.local(turned(p)) - shift);
        let (u, v) = (b - a, c - a);
        let area = u.x * v.y - u.y * v.x;
        if area.abs() < 1e-12 {
            continue;
        }
        let (lo, hi) = (a.min(b).min(c), a.max(b).max(c));
        let from = |x: f64| x.ceil().max(0.0) as usize;
        let to = |x: f64, n: usize| (x.floor() as isize).min(n as isize - 1);
        for j in from(lo.y) as isize..=to(hi.y, ny) {
            for i in from(lo.x) as isize..=to(hi.x, nx) {
                let (px, py) = (i as f64 - a.x, j as f64 - a.y);
                let s = (px * v.y - py * v.x) / area;
                let w = (u.x * py - u.y * px) / area;
                if s < 0.0 || w < 0.0 || s + w > 1.0 {
                    continue;
                }
                let z = a.z + s * u.z + w * v.z;
                // The skin looks up where a column leaves the material.
                let turn = if area > 0.0 { -1 } else { 1 };
                columns[j as usize * nx + i as usize].push((z, turn));
            }
        }
    }
    for (at, mut crossed) in columns.into_iter().enumerate() {
        crossed.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (mut inside, mut next) = (0, 0);
        for k in 0..nz {
            while next < crossed.len() && crossed[next].0 <= k as f64 {
                inside += crossed[next].1;
                next += 1;
            }
            if inside > 0 {
                full[k * nx * ny + at] = 1.0;
            }
        }
    }
}
