// SPDX-License-Identifier: AGPL-3.0-or-later
//! The pressure that keeps the volume of what passes, with weight and surface tension at the
//! faces where the pressure itself pushes (balanced forces, Francois et al. 2006). What is
//! solved for is the pressure less what weighs on it; it jumps at the surface by the
//! difference of the densities times the height of the surface itself, not of the face, so
//! still fluids need no velocity on any cells.

use super::rims::Rim;
use super::state::{Room, State};
use crate::linear::{gcr, Goal, Matrix, Multigrid, Pattern};
use crate::parallel;
use crate::FlowError;
use glam::{DMat3, DVec3};
use std::sync::Arc;

/// In a step no more than this part of a cell may appear or vanish.
const KEPT: f64 = 1e-7;
/// The same where fluid turns into the other one: it does so far faster.
const KEPT_GROWING: f64 = 1e-5;
const ROUNDS: usize = 60;
/// Steps the groups of the multigrid stay as they are.
const STAY: usize = 10;
/// Where cells do not lie squarely the correction for it is at most this part of the main
/// difference: taken from the step before, a larger one could feed itself.
const ASIDE: f64 = 0.5;

pub(super) struct Pusher {
    pattern: Arc<Pattern>,
    grid: Option<Multigrid>,
    age: usize,
}

/// What pushes at a face: the force beside that of the pressure, Pa between the two cells.
pub(super) struct Pushes<'a> {
    pub velocity: &'a [DVec3],
    pub slopes: &'a [DMat3],
    pub time: f64,
    pub step: f64,
    /// Pa: strength of the surface times its bend, by face between cells.
    pub tension: Option<&'a [f64]>,
    /// How fast the volume of a cell grows, by its number and its pressure: 1/s as
    /// `known - eased * pressure`.
    pub grows: Option<&'a (dyn Fn(usize, f64) -> [f64; 2] + Sync)>,
    /// That is so for any pressure, so one round tells it.
    pub straight: bool,
}

/// Rounds in which what grows by the pressure and the pressure find each other.
const GROWN: usize = 4;

impl Pusher {
    pub fn new(pattern: &Arc<Pattern>) -> Pusher {
        Pusher {
            pattern: pattern.clone(),
            grid: None,
            age: 0,
        }
    }

    /// Sets pressure, flows and velocity of `s`, whose shares are those after the step.
    pub fn push(&mut self, room: &Room, s: &mut State, by: &Pushes) -> Result<(), FlowError> {
        let cells = &room.cells;
        let (n, step) = (cells.count(), by.step);
        let share = &s.share;
        let pure = |a: usize, b: usize| share[a] == share[b];
        // The mean density of a face, the jump beside that of the pressure, and what would
        // pass without it.
        let faces: Vec<[f64; 3]> = parallel::collect(cells.faces.len(), 120, |f| {
            let (face, shape) = (&cells.faces[f], &cells.face[f]);
            let (a, b) = (face.from as usize, face.to as usize);
            let (da, db) = (s.density[a], s.density[b]);
            let density = shape.mean(da, db);
            let mut jump = 0.0;
            if da != db {
                let planes = [s.planes[a].as_ref(), s.planes[b].as_ref()];
                let one = |p: usize| match p {
                    0 => room.level(planes[0], a, face.start, s.pull),
                    _ => room.level(planes[1], b, face.end, s.pull),
                };
                let level = match planes.map(|p| p.is_some()) {
                    [true, false] => one(0),
                    [false, true] => one(1),
                    // A cell with hardly anything of one fluid does not know where it lies.
                    _ => {
                        let [x, y] = [a, b].map(|c| (share[c] * (1.0 - share[c])).max(1e-12));
                        (x * one(0) + y * one(1)) / (x + y)
                    }
                };
                jump += level * (db - da);
                if let Some(t) = by.tension {
                    jump -= t[f] * (share[b] - share[a]);
                }
            } else if pure(a, b) {
                // What the slope of the pressure adds where the cells do not lie squarely.
                let aside = s.force[b].dot(shape.shift_to) - s.force[a].dot(shape.shift_from);
                let across = shape.mean(s.force[a], s.force[b]).dot(face.step());
                jump -= within(aside, ASIDE * across);
            }
            let (mut va, mut vb) = (by.velocity[a], by.velocity[b]);
            if pure(a, b) {
                let most = (vb - va).abs() * ASIDE;
                va += (by.slopes[a] * shape.shift_from).clamp(-most, most);
                vb += (by.slopes[b] * shape.shift_to).clamp(-most, most);
            }
            // The heavy side leads.
            let (wa, wb) = ((1.0 - shape.second) * da, shape.second * db);
            let through = ((va * wa + vb * wb) / (wa + wb)).dot(face.area);
            [density, jump, through]
        });
        let ends: Vec<End> = (0..cells.bounds.len())
            .map(|k| End::of(room, s, k, by))
            .collect();
        let eased = |f: usize| cells.face[f].size * step / (cells.face[f].apart * faces[f][0]);

        let mut m = Matrix::zero(&self.pattern);
        for (f, a, b, _) in cells.inner() {
            let c = eased(f);
            m.add_pair(f, a as u32, b as u32, c, c);
        }
        for (e, b) in ends.iter().zip(&cells.bounds) {
            m.add_diag(b.cell as usize, e.eased);
        }
        let missing: Vec<f64> = parallel::collect(n, 80, |c| {
            let mut sum = 0.0;
            for (f, second) in cells.skin.faces(c) {
                let out = faces[f][2] - eased(f) * faces[f][1];
                sum += if second { out } else { -out };
            }
            for k in cells.skin.bounds(c) {
                sum -= ends[k].out - ends[k].eased * ends[k].behind;
            }
            sum
        });
        match by.grows {
            None => {
                self.solve(room, m, &missing, &mut s.pressure, KEPT / step)?;
            }
            Some(grows) => {
                let (rounds, kept) = match by.straight {
                    true => (1, KEPT),
                    false => (GROWN, KEPT_GROWING),
                };
                for _ in 0..rounds {
                    let of = |c: usize| grows(c, s.pressure[c]).map(|v| v * cells.volume[c]);
                    let grown: Vec<[f64; 2]> = parallel::collect(n, 20, of);
                    let mut m = m.clone();
                    let mut missing = missing.clone();
                    for (c, [known, eased]) in grown.into_iter().enumerate() {
                        m.add_diag(c, eased);
                        missing[c] += known;
                    }
                    let part = kept / step;
                    if !self.solve(room, m, &missing, &mut s.pressure, part)? {
                        break;
                    }
                }
            }
        }

        let p = &s.pressure;
        // Force by the length it acts over, N/m³, from the first cell to the second.
        let force = |f: usize| {
            let face = &cells.faces[f];
            (p[face.from as usize] - p[face.to as usize] - faces[f][1]) / cells.face[f].apart
        };
        s.through = parallel::collect(cells.faces.len(), 20, |f| {
            faces[f][2] + step * cells.face[f].size * force(f) / faces[f][0]
        });
        s.out = (ends.iter().zip(&cells.bounds))
            .map(|(e, b)| e.out + e.eased * (p[b.cell as usize] - e.behind))
            .collect();
        // Each cell is sped up as its faces are, the heavier ones first.
        let sped: Vec<DVec3> = parallel::collect(n, 200, |c| {
            let (mut push, mut bears) = (DVec3::ZERO, DMat3::ZERO);
            for (f, _) in cells.skin.faces(c) {
                let (unit, size) = (room.boxes.face[f].unit, cells.face[f].size);
                push += unit * (size * force(f));
                bears += outer(unit) * (size * faces[f][0]);
            }
            for k in cells.skin.bounds(c) {
                let (e, b) = (&ends[k], &cells.bound[k]);
                push += b.unit * ((s.out[k] - e.free) / step * s.density[c]);
                bears += outer(b.unit) * (b.size * s.density[c]);
            }
            bears.inverse() * push
        });
        s.force = (sped.iter().zip(&s.density))
            .map(|(a, d)| *a * *d)
            .collect();
        s.velocity = parallel::collect(n, 6, |c| by.velocity[c] + sped[c] * step);
        Ok(())
    }

    /// `part`: of the volume of a cell that may be missing in a second. Tells whether there
    /// was anything to do.
    fn solve(
        &mut self,
        room: &Room,
        m: Matrix,
        missing: &[f64],
        p: &mut [f64],
        part: f64,
    ) -> Result<bool, FlowError> {
        let grid = match self.grid.take() {
            Some(mut g) if self.age < STAY => {
                self.age += 1;
                g.refill(&m.values);
                g
            }
            _ => {
                self.age = 0;
                Multigrid::new(m)
            }
        };
        let mut left = vec![0.0; p.len()];
        grid.matrix().residual(missing, p, &mut left);
        let size = |v: &[f64]| v.iter().map(|v| v * v).sum::<f64>().sqrt();
        let now = size(&left);
        let allowed = part * size(room.cells.volume);
        if !now.is_finite() {
            return Err(FlowError::Diverged(0));
        }
        if now > allowed {
            let goal = Goal {
                part: (allowed / now).max(1e-13),
                rounds: ROUNDS,
            };
            gcr(&grid, missing, p, goal);
        }
        self.grid = Some(grid);
        Ok(now > allowed)
    }
}

/// `v`, no larger than `most`.
fn within(v: f64, most: f64) -> f64 {
    v.clamp(-most.abs(), most.abs())
}

fn outer(unit: DVec3) -> DMat3 {
    DMat3::from_cols(unit * unit.x, unit * unit.y, unit * unit.z)
}

/// A piece of the boundary for the pressure.
struct End {
    /// m³/s the velocity in the cell alone would send.
    free: f64,
    /// The same with what resists behind it.
    out: f64,
    /// m³/s for each Pa of difference; none where the flow is given.
    eased: f64,
    /// Behind it, less what weighs, Pa.
    behind: f64,
}

impl End {
    fn of(room: &Room, s: &State, k: usize, by: &Pushes) -> End {
        let (b, shape) = (&room.cells.bounds[k], &room.cells.bound[k]);
        let c = b.cell as usize;
        let Rim::Open { pressure, liquid } = room.rims[k] else {
            let comes = room.rims[k].comes(by.time).unwrap_or(0.0);
            let out = -comes * shape.size;
            return End {
                free: out,
                out,
                eased: 0.0,
                behind: 0.0,
            };
        };
        let comes_in = room.density(liquid);
        let high = s.pull.dot(room.cells.centre[c] + b.offset - room.zero);
        // What comes in was at rest, so it lost what it needed for its speed.
        let comes = (-s.out[k] / shape.size).max(0.0);
        let resists = s.resists[k];
        let lost = match resists > 0.0 {
            // A stream that goes on behind the end.
            true => 0.0,
            false => 0.5 * room.density(s.enters[k]) * comes * comes,
        };
        let free = by.velocity[c].dot(b.area);
        let eased = shape.size * by.step / (shape.apart * s.density[c]);
        // Behind it stands `behind + resists * speed`.
        let part = 1.0 / (1.0 + eased * resists / shape.size);
        End {
            free,
            out: free * part,
            eased: eased * part,
            behind: pressure + s.stands[k] - lost + (comes_in - s.density[c]) * high,
        }
    }
}
