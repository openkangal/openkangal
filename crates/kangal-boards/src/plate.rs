// SPDX-License-Identifier: AGPL-3.0-or-later
//! How a board swings (docs/design/boards.md, "Vibration"): a thin plate on
//! the grid of the board, with the bending of Bogner, Fox and Schmit: in each
//! direction the cubic that a height and a slope at both ends give.

use crate::board::{Grid, Rect};
use crate::error::{bad, BoardError};
use kangal_linsolve::{
    largest_pairs, orthonormal, Analysis, Cholesky, Coo, Csr, Pencil, SolveError,
};
use std::f64::consts::TAU;

type Four = [[f64; 4]; 4];

#[derive(Clone, Debug, PartialEq)]
pub struct Plate {
    pub grid: Grid,
    /// mm and MPa.
    pub thickness: f64,
    pub young: f64,
    pub poisson: f64,
    /// Of the bare board, kg/mm².
    pub mass: f64,
    /// What stands on it, kg, spread over its place.
    pub loads: Vec<(Rect, f64)>,
}

/// Where the board is held against moving off its plane.
#[derive(Clone, Debug, PartialEq)]
pub struct Hold {
    pub places: Vec<[f64; 2]>,
    /// Does it hold the slope too?
    pub clamped: bool,
    /// How stiffly a line of them keeps the board from tilting, N·mm for each
    /// radian and each mm of the line; 0: not at all.
    pub turning: f64,
}

/// The equations of a board that is held.
pub(crate) struct System {
    /// The first unknown of each corner of the grid.
    pub corners: Vec<Option<usize>>,
    /// The number of each unknown among those that move.
    pub free: Vec<Option<usize>>,
    pub stiffness: Cholesky,
    mass: Csr,
    /// The mass times a lift of the whole by 1.
    lifted: Vec<f64>,
}

impl System {
    /// `v` of those that move with those that are held.
    pub fn whole(&self, v: &[f64]) -> Vec<f64> {
        let own = |f: &Option<usize>| f.map_or(0.0, |f| v[f]);
        self.free.iter().map(own).collect()
    }
}

/// The lowest motions, each of length 1 in the mass (t).
#[derive(Clone, Debug)]
pub struct Swings {
    grid: Grid,
    /// The first unknown of each corner of the grid.
    corners: Vec<Option<usize>>,
    /// Hz, rising.
    pub frequencies: Vec<f64>,
    /// Per motion the height, and the slopes and the twist times the step.
    vectors: Vec<Vec<f64>>,
    /// Per motion: minus the shape times the mass times a lift by 1.
    pub forces: Vec<f64>,
    /// kg.
    pub mass: f64,
}

/// Integrals of two of the cubics over a length: of themselves, their first
/// and their second derivatives, and of the second of one with the other.
struct Cubics {
    mass: Four,
    slope: Four,
    bend: Four,
    mixed: Four,
}

impl Cubics {
    fn over(h: f64) -> Cubics {
        let times = |c: f64, m: Four| m.map(|r| r.map(|v| c * v));
        let mass = [
            [156.0, 22.0, 54.0, -13.0],
            [22.0, 4.0, 13.0, -3.0],
            [54.0, 13.0, 156.0, -22.0],
            [-13.0, -3.0, -22.0, 4.0],
        ];
        let slope = [
            [36.0, 3.0, -36.0, 3.0],
            [3.0, 4.0, -3.0, -1.0],
            [-36.0, -3.0, 36.0, -3.0],
            [3.0, -1.0, -3.0, 4.0],
        ];
        let bend = [
            [12.0, 6.0, -12.0, 6.0],
            [6.0, 4.0, -6.0, 2.0],
            [-12.0, -6.0, 12.0, -6.0],
            [6.0, 2.0, -6.0, 4.0],
        ];
        // By parts: what stays at the ends, less the slopes.
        let slope = times(1.0 / (30.0 * h), slope);
        let mut mixed = times(-1.0, slope);
        mixed[3][2] += 1.0 / h;
        mixed[1][0] -= 1.0 / h;
        Cubics {
            mass: times(h / 420.0, mass),
            slope,
            bend: times(1.0 / (h * h * h), bend),
            mixed,
        }
    }
}

impl Pencil for System {
    fn size(&self) -> usize {
        self.mass.nrows
    }

    fn solve(&self, b: &[f64]) -> Result<Vec<f64>, SolveError> {
        self.stiffness.solve(b)
    }

    fn solve_all(&self, b: &[Vec<f64>]) -> Result<Vec<Vec<f64>>, SolveError> {
        self.stiffness.solve_all(b)
    }

    fn mass(&self, x: &[f64], y: &mut [f64]) {
        self.mass.matvec(x, y);
    }
}

/// The numbers of the corners of a cell, those along the first axis first.
pub(crate) fn corners_of(grid: &Grid, cell: usize) -> [usize; 4] {
    let [i, j] = grid.cell(cell);
    let row = grid.count[0] + 1;
    [[i, j], [i + 1, j], [i, j + 1], [i + 1, j + 1]].map(|[i, j]| j * row + i)
}

/// The 16 unknowns of a cell as (corner, which of its four, the cubic along
/// the first and along the second axis).
pub(crate) fn unknowns() -> impl Iterator<Item = (usize, usize, usize, usize)> {
    (0..16).map(|n| {
        let (p, q) = (n % 4, n / 4);
        (p / 2 + 2 * (q / 2), p % 2 + 2 * (q % 2), p, q)
    })
}

impl Plate {
    fn check(&self) -> Result<(), BoardError> {
        let above = |v: f64| v > 0.0 && v.is_finite();
        let loads = (self.loads.iter()).all(|(_, m)| *m >= 0.0 && m.is_finite());
        let sound = above(self.thickness)
            && above(self.young)
            && above(self.mass)
            && self.poisson > -1.0
            && self.poisson <= 0.5
            && loads;
        sound
            .then_some(())
            .ok_or_else(|| bad("the stiffness or the mass of the board"))
    }

    /// t/mm² in each cell.
    fn weights(&self) -> Vec<f64> {
        const TONNE: f64 = 1e-3;
        let mut out = vec![TONNE * self.mass; self.grid.inside.len()];
        for (place, mass) in &self.loads {
            let under = self.grid.under(place);
            let each = TONNE * mass / (under.len().max(1) as f64 * self.grid.area());
            under.into_iter().for_each(|n| out[n] += each);
        }
        out
    }

    /// Bending stiffness, N·mm.
    fn bending(&self) -> f64 {
        self.young * self.thickness.powi(3) / (12.0 * (1.0 - self.poisson * self.poisson))
    }

    pub(crate) fn system(
        &self,
        holds: &[Hold],
        stopped: &dyn Fn() -> bool,
    ) -> Result<System, BoardError> {
        self.check()?;
        if !holds
            .iter()
            .all(|h| h.turning >= 0.0 && h.turning.is_finite())
        {
            return Err(bad("how stiffly a hold keeps the board from tilting"));
        }
        let grid = &self.grid;
        let mut corners = vec![None; (grid.count[0] + 1) * (grid.count[1] + 1)];
        let mut size = 0;
        for c in grid.cells().flat_map(|n| corners_of(grid, n)) {
            if corners[c].is_none() {
                corners[c] = Some(size);
                size += 4;
            }
        }
        let fixed = fixed(grid, &corners, holds, size)?;
        let mut free = vec![None; size];
        let mut left = 0;
        for (own, _) in free.iter_mut().zip(&fixed).filter(|(_, f)| !**f) {
            *own = Some(left);
            left += 1;
        }
        let [cx, cy] = grid.step.map(Cubics::over);
        let nu = self.poisson;
        let bending = self.bending();
        let weights = self.weights();
        let (mut stiffness, mut mass) = (Coo::new(left, left), Coo::new(left, left));
        let mut lifted = vec![0.0; left];
        let own: Vec<_> = unknowns().collect();
        for n in grid.cells() {
            let at = corners_of(grid, n).map(|c| corners[c].unwrap_or_default());
            for &(a, i, p, q) in &own {
                let Some(row) = free[at[a] + i] else { continue };
                for &(b, j, r, s) in &own {
                    let m = weights[n] * cx.mass[p][r] * cy.mass[q][s];
                    if j == 0 {
                        lifted[row] += m;
                    }
                    let Some(column) = free[at[b] + j] else {
                        continue;
                    };
                    let both = cx.mixed[p][r] * cy.mixed[s][q] + cx.mixed[r][p] * cy.mixed[q][s];
                    let k = cx.bend[p][r] * cy.mass[q][s]
                        + cx.mass[p][r] * cy.bend[q][s]
                        + nu * both
                        + 2.0 * (1.0 - nu) * cx.slope[p][r] * cy.slope[q][s];
                    stiffness.push(row, column, bending * k);
                    mass.push(row, column, m);
                }
            }
        }
        for hold in holds.iter().filter(|h| h.turning > 0.0) {
            for (row, column, k) in tilting(grid, &corners, hold) {
                if let Some((row, column)) = free[row].zip(free[column]) {
                    stiffness.push(row, column, k);
                }
            }
        }
        let stiffness = stiffness.to_csr();
        let factor = Analysis::of(&stiffness).and_then(|a| a.factor(&stiffness, stopped));
        let stiffness = factor.map_err(|e| match e {
            SolveError::NotPositiveDefinite => BoardError::Free,
            e => e.into(),
        })?;
        Ok(System {
            corners,
            free,
            stiffness,
            mass: mass.to_csr(),
            lifted,
        })
    }

    /// The `count` lowest motions of the board held at `holds`.
    pub fn swings(
        &self,
        holds: &[Hold],
        count: usize,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Swings, BoardError> {
        let system = self.system(holds, stopped)?;
        let (grid, weights) = (&self.grid, self.weights());
        let pairs = largest_pairs(&system, &[], count, stopped)?;
        let theta: Vec<f64> = pairs.iter().map(|p| p.theta).collect();
        let vectors = orthonormal(&system, pairs.into_iter().map(|p| p.vector).collect());
        let force = |v: &Vec<f64>| {
            -v.iter()
                .zip(&system.lifted)
                .map(|(a, b)| a * b)
                .sum::<f64>()
        };
        let area = grid.area();
        Ok(Swings {
            frequencies: theta.iter().map(|t| t.sqrt().recip() / TAU).collect(),
            forces: vectors.iter().map(force).collect(),
            vectors: vectors.iter().map(|v| system.whole(v)).collect(),
            mass: 1e3 * grid.cells().map(|n| weights[n] * area).sum::<f64>(),
            corners: system.corners,
            grid: grid.clone(),
        })
    }
}

/// The corner of the known ones that is nearest to `p`.
fn nearest(grid: &Grid, known: &[usize], p: &[f64; 2]) -> Option<usize> {
    let far = |c: &usize| {
        let q = grid.corner(*c);
        (p[0] - q[0]).hypot(p[1] - q[1])
    };
    let all = known.iter().copied();
    all.min_by(|a, b| far(a).total_cmp(&far(b)))
}

fn known(corners: &[Option<usize>]) -> Vec<usize> {
    let all = 0..corners.len();
    all.filter(|c| corners[*c].is_some()).collect()
}

/// The springs of a hold that turns with the board but not freely: along each
/// side of a cell between two held corners, the slope across it (stored times
/// the step) runs as the cubics do.
fn tilting(grid: &Grid, corners: &[Option<usize>], hold: &Hold) -> Vec<(usize, usize, f64)> {
    let row = grid.count[0] + 1;
    let known = known(corners);
    let mut held = vec![false; corners.len()];
    for p in &hold.places {
        if let Some(c) = nearest(grid, &known, p) {
            held[c] = true;
        }
    }
    let mut out = Vec::new();
    for c in (0..held.len()).filter(|c| held[*c]) {
        let at = [c % row, c / row];
        for (axis, way) in [1, row].into_iter().enumerate() {
            if at[axis] == grid.count[axis] || !held[c + way] {
                continue;
            }
            let along = Cubics::over(grid.step[axis]).mass;
            let across = 1 - axis;
            let k = hold.turning / grid.step[across].powi(2);
            // The slope across and the twist at both ends.
            let first = [c, c + way].map(|c| corners[c].unwrap_or_default());
            let slope = [2, 1][axis];
            let own = [
                first[0] + slope,
                first[0] + 3,
                first[1] + slope,
                first[1] + 3,
            ];
            for (p, a) in own.iter().enumerate() {
                for (r, b) in own.iter().enumerate() {
                    out.push((*a, *b, k * along[p][r]));
                }
            }
        }
    }
    out
}

/// Which unknowns the holds take away. Slopes along a held line go too: a line
/// that does not move has none.
fn fixed(
    grid: &Grid,
    corners: &[Option<usize>],
    holds: &[Hold],
    size: usize,
) -> Result<Vec<bool>, BoardError> {
    let row = grid.count[0] + 1;
    let known = known(corners);
    let mut held = vec![false; corners.len()];
    let mut out = vec![false; size];
    let mut clamped = false;
    for hold in holds {
        for p in &hold.places {
            let Some(c) = nearest(grid, &known, p) else {
                continue;
            };
            held[c] = true;
            let first = corners[c].unwrap_or_default();
            out[first] = true;
            if hold.clamped {
                out[first..first + 4].fill(true);
                clamped = true;
            }
        }
    }
    let on: Vec<usize> = known.iter().copied().filter(|c| held[*c]).collect();
    for &c in &on {
        let first = corners[c].unwrap_or_default();
        let beside = |way: usize, at: usize, last: usize| {
            (at > 0 && held[c - way]) || (at < last && held[c + way])
        };
        out[first + 1] |= beside(1, c % row, grid.count[0]);
        out[first + 2] |= beside(row, c / row, grid.count[1]);
    }
    let stiff = |h: &Hold| h.turning > 0.0 && !tilting(grid, corners, h).is_empty();
    if !clamped
        && !holds.iter().any(stiff)
        && !spread(&on.iter().map(|c| grid.corner(*c)).collect::<Vec<_>>())
    {
        return Err(BoardError::Free);
    }
    Ok(out)
}

/// Do the places lie on more than one line?
fn spread(places: &[[f64; 2]]) -> bool {
    let Some(first) = places.first() else {
        return false;
    };
    let from = |p: &[f64; 2]| [p[0] - first[0], p[1] - first[1]];
    let length = |d: &[f64; 2]| d[0].hypot(d[1]);
    let all: Vec<_> = places.iter().map(from).collect();
    let Some(far) = (all.iter()).max_by(|a, b| length(a).total_cmp(&length(b))) else {
        return false;
    };
    let off = |d: &[f64; 2]| (far[0] * d[1] - far[1] * d[0]).abs();
    all.iter().any(|d| off(d) > 1e-6 * length(far).powi(2))
}

/// The cubics in the middle of a length of `h`, and their second derivatives.
fn middle(h: f64) -> [[f64; 4]; 3] {
    [
        [0.5, 0.125, 0.5, -0.125],
        [-1.5, -0.25, 1.5, -0.25].map(|v| v / h),
        [0.0, -1.0, 0.0, 1.0].map(|v| v / (h * h)),
    ]
}

impl Swings {
    /// The height of motion `k` in the middle of each cell of the grid.
    pub fn heights(&self, k: usize) -> Vec<f64> {
        let [x, y] = self.grid.step.map(middle);
        let cells = 0..self.grid.inside.len();
        cells
            .map(|n| match self.grid.inside[n] {
                true => self.sum(k, n, &x[0], &y[0]),
                false => 0.0,
            })
            .collect()
    }

    /// The height of motion `k` at the corners of the cells, `None` off the
    /// board; along the first axis, then the second.
    pub fn corners(&self, k: usize) -> Vec<Option<f64>> {
        let own = |c: &Option<usize>| c.map(|c| self.vectors[k][c]);
        self.corners.iter().map(own).collect()
    }

    fn sum(&self, k: usize, cell: usize, x: &[f64; 4], y: &[f64; 4]) -> f64 {
        let at = corners_of(&self.grid, cell).map(|c| self.corners[c].unwrap_or_default());
        let own =
            |(c, i, p, q): (usize, usize, usize, usize)| self.vectors[k][at[c] + i] * x[p] * y[q];
        unknowns().map(own).sum()
    }

    /// How much the board bends along the first axis of `place` in motion `k`,
    /// 1/mm: the mean under it.
    pub fn bend(&self, k: usize, place: &Rect) -> f64 {
        let [x, y] = self.grid.step.map(middle);
        let (sin, cos) = place.turned.sin_cos();
        let under = self.grid.under(place);
        let one = |n: &usize| {
            cos * cos * self.sum(k, *n, &x[2], &y[0])
                + sin * sin * self.sum(k, *n, &x[0], &y[2])
                + 2.0 * sin * cos * self.sum(k, *n, &x[1], &y[1])
        };
        under.iter().map(one).sum::<f64>() / under.len().max(1) as f64
    }

    /// The part of the mass that moves along with these motions when the
    /// frame shakes, 0 to 1.
    pub fn moved(&self) -> f64 {
        1e3 * self.forces.iter().map(|f| f * f).sum::<f64>() / self.mass
    }
}
