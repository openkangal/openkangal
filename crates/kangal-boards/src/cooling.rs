// SPDX-License-Identifier: AGPL-3.0-or-later
//! The steady temperatures of a board and its parts (docs/design/boards.md,
//! "Temperatures"): every layer in cells that pass heat to their neighbours,
//! every part as its junction and its case.

use crate::air::Surroundings;
use crate::board::{Board, Side, Top};
use crate::error::{bad, BoardError};
use crate::stack::COPPER;
use kangal_linsolve::{Analysis, Coo};

/// So often the films are found anew for the temperatures they made.
const ROUNDS: usize = 60;
/// The temperatures are settled when none changes by more, K.
const SETTLED: f64 = 0.005;
/// The films of the next round are the mean of these two: warm air rises the
/// faster the warmer the board is, which overshoots.
const NEW: f64 = 0.7;
/// No part gets warmer than this, K: beyond it nothing here holds.
const WARMEST: f64 = 5000.0;

/// What a part does.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PartHeat {
    /// K.
    pub junction: f64,
    pub case: f64,
    /// The mean of the board under it.
    pub board: f64,
    /// W.
    pub into_board: f64,
    pub through_top: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cooled {
    /// K, of the cells of the grid on the top and the bottom; those beside the
    /// board have the temperature of the surroundings.
    pub top: Vec<f64>,
    pub bottom: Vec<f64>,
    pub parts: Vec<PartHeat>,
    /// W the bare board gives to the air and radiates, on its top and its
    /// bottom.
    pub from_board: [f64; 2],
    /// What leaves over what the parts make, less 1.
    pub balance: f64,
    /// The mean films of the bare board, W/(mm²·K), without radiation.
    pub films: [f64; 2],
    pub rounds: usize,
}

/// Equations for temperatures over that of the surroundings.
pub(crate) struct Network<'a> {
    pub board: &'a Board,
    /// The unknown of each cell of the grid in the first slab.
    place: Vec<Option<usize>>,
    /// Cells on the board.
    pub cells: Vec<usize>,
    pub slabs: usize,
    /// Between two unknowns, W/K, always there.
    pub fixed: Vec<(usize, usize, f64)>,
    /// By side: is the cell under a part?
    covered: [Vec<bool>; 2],
    /// The cells under each part and their share of its heat.
    under: Vec<Vec<(usize, f64)>>,
}

fn side(s: Side) -> usize {
    match s {
        Side::Top => 0,
        Side::Bottom => 1,
    }
}

impl<'a> Network<'a> {
    pub fn new(board: &'a Board) -> Network<'a> {
        let grid = &board.grid;
        let cells: Vec<usize> = grid.cells().collect();
        let mut place = vec![None; grid.inside.len()];
        for (i, n) in cells.iter().enumerate() {
            place[*n] = Some(i);
        }
        let mut covered = [0, 1].map(|_| vec![false; grid.inside.len()]);
        let mut under = Vec::new();
        for p in &board.parts {
            let own = grid.under(&p.place);
            for n in &own {
                covered[side(p.side)][*n] = true;
            }
            let share = 1.0 / own.len().max(1) as f64;
            under.push(own.into_iter().map(|n| (n, share)).collect());
        }
        let mut out = Network {
            board,
            place,
            cells,
            slabs: board.sheet.slabs().len(),
            fixed: Vec::new(),
            covered,
            under,
        };
        out.conduct();
        out.stand();
        out
    }

    pub fn unknowns(&self) -> usize {
        self.slabs * self.cells.len() + 2 * self.board.parts.len()
    }

    /// The unknown of cell `n` in slab `s`.
    pub fn at(&self, s: usize, n: usize) -> Option<usize> {
        Some(s * self.cells.len() + self.place[n]?)
    }

    /// The unknowns of the junction and the case of part `p`.
    pub fn of_part(&self, p: usize) -> [usize; 2] {
        let first = self.slabs * self.cells.len() + 2 * p;
        [first, first + 1]
    }

    /// The unknown on the surface of `side` (0: top) of cell `n`.
    fn surface(&self, side: usize, n: usize) -> Option<usize> {
        self.at(if side == 0 { 0 } else { self.slabs - 1 }, n)
    }

    /// The heat between the cells.
    fn conduct(&mut self) {
        let (grid, sheet) = (&self.board.grid, &self.board.sheet);
        let slabs = sheet.slabs();
        let none = vec![0.0; grid.inside.len()];
        let shares: Vec<Vec<f64>> = slabs
            .iter()
            .map(|s| {
                s.layer
                    .map_or_else(|| none.clone(), |l| self.board.shares(l))
            })
            .collect();
        let pierced = self.board.pierced();
        let mut out = Vec::new();
        for (s, slab) in slabs.iter().enumerate() {
            let along = |n: usize| match slab.layer {
                Some(l) => sheet.along(&sheet.layers[l], shares[s][n]),
                None => sheet.laminate[0],
            };
            for &n in &self.cells {
                let [i, j] = grid.cell(n);
                for (axis, next) in [[i + 1, j], [i, j + 1]].into_iter().enumerate() {
                    if next[axis] >= grid.count[axis] {
                        continue;
                    }
                    let m = grid.number(next);
                    let Some((a, b)) = self.at(s, n).zip(self.at(s, m)) else {
                        continue;
                    };
                    let width = slab.thickness * grid.step[1 - axis];
                    let half = grid.step[axis] / 2.0;
                    let resists = half / along(n) + half / along(m);
                    out.push((a, b, width / resists));
                }
                // Down to the next slab; vias carry heat beside the rest.
                if let Some(below) = slabs.get(s + 1) {
                    let resists = slab.thickness / (2.0 * sheet.through(slab, shares[s][n]))
                        + below.thickness / (2.0 * sheet.through(below, shares[s + 1][n]));
                    let way = 0.5 * (slab.thickness + below.thickness);
                    let g = (1.0 - pierced[n]) / resists + pierced[n] * COPPER / way;
                    if let Some((a, b)) = self.at(s, n).zip(self.at(s + 1, n)) {
                        out.push((a, b, grid.area() * g));
                    }
                }
            }
        }
        self.fixed = out;
    }

    /// The parts on their cells.
    fn stand(&mut self) {
        for (p, part) in self.board.parts.iter().enumerate() {
            let [junction, case] = self.of_part(p);
            self.fixed.push((junction, case, 1.0 / part.to_case));
            for &(n, share) in &self.under[p] {
                if let Some(cell) = self.surface(side(part.side), n) {
                    self.fixed.push((junction, cell, share / part.to_board));
                }
            }
        }
    }

    /// What leads from unknowns to a given temperature: the unknown, W/K and K
    /// over the surroundings.
    pub fn ways_out(&self, s: &Surroundings, t: &[f64]) -> Vec<(usize, f64, f64)> {
        let mut out = Vec::new();
        for on in 0..2 {
            let mean = self.mean(on, t) + s.around;
            for &n in &self.cells {
                let Some(cell) = self.surface(on, n).filter(|_| !self.covered[on][n]) else {
                    continue;
                };
                let [h, at] = s.film(on == 0, n, mean);
                let area = self.board.grid.area();
                out.push((cell, h * area, at - s.around));
                out.push((cell, s.radiated(t[cell] + s.around) * area, 0.0));
            }
        }
        for (p, part) in self.board.parts.iter().enumerate() {
            let [_, case] = self.of_part(p);
            let area = part.place.area();
            match part.top {
                Top::Air => {
                    let warm = t[case] + s.around;
                    let over: Vec<[f64; 2]> = (self.under[p].iter())
                        .map(|(n, _)| s.film(part.side == Side::Top, *n, warm))
                        .collect();
                    let share = area / over.len().max(1) as f64;
                    let films = over.iter().map(|[h, at]| (case, h * share, at - s.around));
                    out.extend(films);
                    out.push((case, s.radiated(warm) * area, 0.0));
                }
                Top::Sink { filler, sink } => out.push((case, 1.0 / (filler + sink), 0.0)),
                // Held right at the wall it would have no resistance at all.
                Top::Wall { filler, at } => {
                    out.push((case, 1.0 / filler.max(1e-6), at - s.around));
                }
            }
        }
        out
    }

    /// The mean of the bare board on a side.
    fn mean(&self, on: usize, t: &[f64]) -> f64 {
        let bare = self.cells.iter().filter(|n| !self.covered[on][**n]);
        let all: Vec<f64> = bare
            .filter_map(|n| Some(t[self.surface(on, *n)?]))
            .collect();
        all.iter().sum::<f64>() / all.len().max(1) as f64
    }

    /// The junction, the case and the board under each part, over the
    /// surroundings.
    pub fn parts(&self, t: &[f64]) -> Vec<[f64; 3]> {
        let one = |(p, own): (usize, &crate::Part)| {
            let [junction, case] = self.of_part(p).map(|i| t[i]);
            let cells = self.under[p].iter();
            let board: f64 = cells
                .filter_map(|(n, share)| Some(share * t[self.surface(side(own.side), *n)?]))
                .sum();
            [junction, case, board]
        };
        self.board.parts.iter().enumerate().map(one).collect()
    }

    pub fn found(&self, s: &Surroundings, t: &[f64], rounds: usize) -> Cooled {
        let out = self.ways_out(s, t);
        let heat = |(i, g, at): &(usize, f64, f64)| g * (t[*i] - at);
        let left: f64 = out.iter().map(heat).sum();
        let made: f64 = self.board.parts.iter().map(|p| p.power).sum();
        let first = self.of_part(0)[0];
        let last_slab = (self.slabs - 1) * self.cells.len();
        let of = |top: bool| -> f64 {
            let own = out.iter().filter(|(i, ..)| match top {
                true => *i < self.cells.len(),
                false => (last_slab..first).contains(i),
            });
            own.map(heat).sum()
        };
        let on_side = |on: usize| -> Vec<f64> {
            let value = |n| self.surface(on, n).map_or(0.0, |i| t[i]) + s.around;
            (0..self.place.len()).map(value).collect()
        };
        let films = [0, 1].map(|on| {
            let mean = self.mean(on, t) + s.around;
            let all = self.cells.iter().map(|n| s.film(on == 0, *n, mean)[0]);
            all.sum::<f64>() / self.cells.len() as f64
        });
        let part = |([junction, case, board], own): ([f64; 3], &crate::Part)| PartHeat {
            junction: junction + s.around,
            case: case + s.around,
            board: board + s.around,
            into_board: (junction - board) / own.to_board,
            through_top: (junction - case) / own.to_case,
        };
        Cooled {
            top: on_side(0),
            bottom: on_side(1),
            parts: self
                .parts(t)
                .into_iter()
                .zip(&self.board.parts)
                .map(part)
                .collect(),
            from_board: [of(true), of(false)],
            balance: if made > 0.0 { left / made - 1.0 } else { 0.0 },
            films,
            rounds,
        }
    }
}

/// The temperatures of `board` in `surroundings` when they no longer change.
pub fn cool(
    board: &Board,
    surroundings: &Surroundings,
    stopped: &dyn Fn() -> bool,
) -> Result<Cooled, BoardError> {
    let net = checked(board, surroundings)?;
    let (t, rounds) = settled(&net, surroundings, stopped)?;
    Ok(net.found(surroundings, &t, rounds))
}

/// The equations of a board whose values can be.
pub(crate) fn checked<'a>(
    board: &'a Board,
    surroundings: &Surroundings,
) -> Result<Network<'a>, BoardError> {
    board.check()?;
    surroundings.check(board.grid.inside.len())?;
    Ok(Network::new(board))
}

/// The temperatures over the surroundings when they no longer change, and
/// after how many rounds.
pub(crate) fn settled(
    net: &Network,
    surroundings: &Surroundings,
    stopped: &dyn Fn() -> bool,
) -> Result<(Vec<f64>, usize), BoardError> {
    let board = net.board;
    let count = net.unknowns();
    // Warmer than the surroundings, or still air would not begin to move.
    let mut t = vec![10.0; count];
    let mut analysis = None;
    let mut change = f64::INFINITY;
    for round in 1..=ROUNDS {
        if stopped() {
            return Err(BoardError::Stopped);
        }
        let mut lines = Coo::new(count, count);
        for &(a, b, g) in &net.fixed {
            lines.push(a, a, g);
            lines.push(b, b, g);
            lines.push(a, b, -g);
            lines.push(b, a, -g);
        }
        let mut right = vec![0.0; count];
        for (p, part) in board.parts.iter().enumerate() {
            right[net.of_part(p)[0]] = part.power;
        }
        let mut out = 0.0;
        for (i, g, at) in net.ways_out(surroundings, &t) {
            lines.push(i, i, g);
            right[i] += g * at;
            out += g;
        }
        if out <= 0.0 {
            return Err(BoardError::NoWayOut);
        }
        let matrix = lines.to_csr();
        let known = match &analysis {
            Some(a) => a,
            None => analysis.insert(Analysis::of(&matrix)?),
        };
        let found = known.factor(&matrix, stopped)?.solve(&right)?;
        if found.iter().any(|v| !v.is_finite() || *v > WARMEST) {
            return Err(bad(
                "the parts get far too hot for these values: look at their power and at what cools \
                 them",
            ));
        }
        let pairs = found.iter().zip(&t);
        change = pairs
            .map(|(a, b)| (a - b).abs())
            .fold(0.0, kangal_field::larger);
        if change <= SETTLED {
            return Ok((found, round));
        }
        for (own, new) in t.iter_mut().zip(&found) {
            *own += NEW * (new - *own);
        }
    }
    Err(BoardError::NotSettled(change))
}
