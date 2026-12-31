// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which cells a computed flow wants halved: those whose own straight line misses that of their
//! neighbours by most, times their volume (docs/design/flow-following.md).

use crate::{Flow, Mesh};
use glam::{DMat3, DVec3};

/// What the values of a flow are measured by.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Measures {
    /// m/s, Pa, K; a value whose measure is 0 is left out.
    pub speed: f64,
    pub pressure: f64,
    pub temperature: f64,
}

/// What the smaller cells are for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum For {
    /// The flow as a whole, as a picture shows it.
    #[default]
    Picture,
    /// Forces and losses: cells at walls and where the flow is fast count for more.
    Numbers,
}

/// How many cells may be halved.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Budget {
    /// The part of all that is wrong which is taken on.
    pub share: f64,
    /// Cells there may be more afterwards.
    pub more: usize,
    /// What a halved cell becomes: 8, or 4 where the flow does not change along one way.
    pub pieces: usize,
    /// No cell is made smaller than this, m.
    pub least: f64,
}

impl Budget {
    pub const SHARE: f64 = 0.7;
}

/// From this jump on, over its measure, there is a shock or an edge: its neighbours are halved
/// too, for it moves as it gets sharp.
const SHOCK: f64 = 0.1;
/// Cells at walls count so many times for forces.
const AT_WALLS: f64 = 3.0;
/// A face counts for a cell at a wall when it stands on the wall, to this cosine.
const STANDS: f64 = 0.5;

/// By cell of the fluid how far the straight lines through its values and those of a neighbour
/// lie apart at the face between them, over their measures: the largest of all faces and values.
pub fn jumps(flow: &Flow, mesh: &Mesh, by: &Measures) -> Vec<f64> {
    let mut walls = vec![DVec3::ZERO; mesh.fluid];
    for b in &mesh.bounds {
        if matches!(b.place, crate::Place::Wall(_)) {
            walls[b.cell as usize] += b.area;
        }
    }
    let walls: Vec<DVec3> = walls.iter().map(|a| a.normalize_or_zero()).collect();
    let slopes = Slopes::of(mesh);
    let mut out = vec![0.0; mesh.fluid];
    let mut add = |of: &dyn Fn(usize) -> f64, measure: f64| {
        if !(measure > 0.0 && measure.is_finite()) {
            return;
        }
        let slope = slopes.slope(mesh, of);
        for f in slopes.faces(mesh) {
            let (a, b) = (f.from as usize, f.to as usize);
            let here = of(a) + slope[a].dot(f.start);
            let there = of(b) + slope[b].dot(f.end);
            let jump = (here - there).abs() / measure;
            let way = f.area.normalize_or_zero();
            for c in [a, b] {
                // Towards a wall the law of the wall bends the values: no fault.
                if way.dot(walls[c]).abs() < STANDS && jump > out[c] {
                    out[c] = jump;
                }
            }
        }
    };
    for k in 0..3 {
        add(&|c| flow.velocity[c][k], by.speed);
    }
    add(&|c| flow.pressure[c], by.pressure);
    if flow.temperature.len() >= mesh.fluid {
        add(&|c| flow.temperature[c], by.temperature);
    }
    if flow.substance.len() >= mesh.fluid {
        add(&|c| flow.substance[c], 1.0);
    }
    out
}

/// The cells to halve, the worst first. `jumps`: of [`jumps`]; `sizes`: of the whole cubes the
/// cells were cut from, m, 0 for one that cannot be halved.
pub fn to_halve(
    flow: &Flow,
    mesh: &Mesh,
    (jumps, sizes): (&[f64], &[f64]),
    (what, speed): (For, f64),
    budget: &Budget,
) -> Vec<usize> {
    let mut at_wall = vec![1.0; mesh.fluid];
    if what == For::Numbers {
        for b in &mesh.bounds {
            if matches!(b.place, crate::Place::Wall(_)) {
                at_wall[b.cell as usize] = AT_WALLS;
            }
        }
    }
    let weight = |c: usize| match what {
        For::Picture => mesh.volume[c],
        For::Numbers => mesh.volume[c] * at_wall[c] * flow.velocity[c].length() / speed,
    };
    let may = |c: usize| sizes[c] > 1.5 * budget.least;
    let mut worst: Vec<(f64, usize)> = (0..mesh.fluid)
        .filter(|c| may(*c))
        .map(|c| (jumps[c] * weight(c), c))
        .filter(|(s, _)| *s > 0.0 && s.is_finite())
        .collect();
    // The number breaks a tie, so that the same flow always asks for the same.
    worst.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    let whole: f64 = worst.iter().map(|w| w.0).sum();
    let most = budget.more / (budget.pieces - 1).max(1);
    let mut taken = vec![false; mesh.fluid];
    let mut out = Vec::new();
    let mut sum = 0.0;
    for (s, c) in worst {
        if sum >= budget.share * whole || out.len() >= most {
            break;
        }
        sum += s;
        taken[c] = true;
        out.push(c);
    }
    let sharp: Vec<bool> = (0..mesh.fluid)
        .map(|c| taken[c] && jumps[c] > SHOCK)
        .collect();
    for f in &mesh.faces {
        for (a, b) in [(f.from, f.to), (f.to, f.from)] {
            let (a, b) = (a as usize, b as usize);
            if sharp[a] && !taken[b] && may(b) && out.len() < most {
                taken[b] = true;
                out.push(b);
            }
        }
    }
    out
}

/// What turns the differences to the neighbours into a slope, by least squares.
struct Slopes {
    solves: Vec<DMat3>,
}

impl Slopes {
    /// Without those that lead across the ends of a ring: their values are turned.
    fn faces<'a>(&self, mesh: &'a Mesh) -> &'a [crate::Face] {
        let end = mesh.sector.map_or(mesh.faces.len(), |s| s.first);
        &mesh.faces[..end]
    }

    fn of(mesh: &Mesh) -> Slopes {
        let mut sums = vec![DMat3::ZERO; mesh.fluid];
        let mut out = Slopes { solves: Vec::new() };
        for f in out.faces(mesh) {
            let d = f.step();
            let one = outer(d, d / d.length_squared());
            sums[f.from as usize] += one;
            sums[f.to as usize] += one;
        }
        out.solves = (sums.iter())
            .map(|m| {
                // A way with no neighbour, as across a flat room, gets no slope.
                let trace = m.x_axis.x + m.y_axis.y + m.z_axis.z;
                let some = 1e-9 * trace.max(f64::MIN_POSITIVE);
                (*m + DMat3::from_diagonal(DVec3::splat(some))).inverse()
            })
            .collect();
        out
    }

    fn slope(&self, mesh: &Mesh, of: &dyn Fn(usize) -> f64) -> Vec<DVec3> {
        let mut sums = vec![DVec3::ZERO; mesh.fluid];
        for f in self.faces(mesh) {
            let (a, b) = (f.from as usize, f.to as usize);
            let d = f.step();
            let own = d * ((of(b) - of(a)) / d.length_squared());
            sums[a] += own;
            sums[b] += own;
        }
        let all = sums.iter().zip(&self.solves);
        all.map(|(s, m)| {
            let g = *m * *s;
            if g.is_finite() {
                g
            } else {
                DVec3::ZERO
            }
        })
        .collect()
    }
}

/// `a` times `b` lying down.
fn outer(a: DVec3, b: DVec3) -> DMat3 {
    DMat3::from_cols(a * b.x, a * b.y, a * b.z)
}

#[cfg(test)]
#[path = "../follow_tests.rs"]
mod tests;
