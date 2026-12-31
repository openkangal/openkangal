// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the walls say of the cells at them, the same for every set of equations.

use super::law::energy_of;
use super::real::Real;
use super::{Around, Before, BETA_STAR, KAPPA};
use glam::{DMat3, DVec3};

/// Up to this distance from the wall, in wall units, the film leaves nothing of the
/// fluctuations, and the rate they die away with is known: it rises like one over the square
/// of the distance, too steeply to be solved for.
const FILM: f64 = 2.5;
/// Up to here, in wall units, it falls nearly like that; farther out thin cells follow it alone.
const STEEP: f64 = 20.0;

pub(super) struct Layer<'a> {
    /// The cells that touch a wall.
    pub at: Vec<Option<WallCell>>,
    /// The part of `omega` that dies away with itself at a wall, by the equations in use.
    pub film: f64,
    /// Of each cell to the nearest wall, m.
    pub away: &'a [f64],
    pub friction: &'a [f64],
    pub rough: &'a [f64],
    pub flat: &'a [(u32, u32)],
    pub past: &'a [Before],
    /// Swirl and bent walls damp the turbulence or feed it.
    pub bends: bool,
}

/// The law of the wall in a cell beside it.
#[derive(Clone, Copy, Default)]
pub(super) struct WallCell {
    pub omega: f64,
    /// Energy made, W/m³: the mean over the cell, or that at its middle by the
    /// logarithmic law if this is less. Near the film it is far more.
    pub makes: f64,
    /// The velocity that measures the layer, m/s, and how far the middle is from the wall, m.
    pub star: f64,
    pub apart: f64,
    /// Into the fluid, and the way it goes along the wall.
    pub up: DVec3,
    pub along: DVec3,
}

impl WallCell {
    /// Does the middle of the cell lie beyond the film?
    pub fn is_beyond(&self, nu: f64) -> bool {
        self.star * self.apart / nu > FILM
    }
}

impl Layer<'_> {
    /// The value of `omega` in the cells at walls.
    pub fn omegas(&self) -> Vec<Option<f64>> {
        let own = |w: &Option<WallCell>| w.as_ref().map(|w| w.omega);
        self.at.iter().map(own).collect()
    }

    /// The flat cells within the film: the rate there is told in `fixed`, those at the wall
    /// itself keep theirs. Gives the cells without fluctuations; `None`: there are no flat ones.
    pub fn film(&self, a: &Around, fixed: &mut [Option<f64>]) -> Option<Vec<Option<f64>>> {
        if self.flat.is_empty() {
            return None;
        }
        let mut still = vec![None; fixed.len()];
        for (cell, piece) in self.flat {
            let i = *cell as usize;
            let (y, nu, star) = (self.away[i], a.nu(i), self.friction[*piece as usize]);
            // Rough walls have no film, and before the first round nothing is known.
            let grains = self.rough[*piece as usize] * star / nu;
            if star <= 0.0 || star * y / nu >= FILM || grains > FILM {
                continue;
            }
            still[i] = Some(0.0);
            fixed[i].get_or_insert(6.0 * nu / (self.film * y * y));
        }
        Some(still)
    }

    /// Near a wall the rate rises like one over the square of the distance. The slope between
    /// two cells tells too much of that where they are not very thin, and the rate a few cells out
    /// came out too high: friction 8 % too low with the first cell at one wall unit, 3 % with
    /// this. So the faces of flat cells pass what that law passes there.
    pub fn steepen(&self, a: &Around, spreads: &mut [f64]) {
        if self.flat.is_empty() {
            return;
        }
        let mut near = vec![u32::MAX; self.away.len()];
        for (cell, piece) in self.flat {
            let i = *cell as usize;
            let (nu, star) = (a.nu(i), self.friction[*piece as usize]);
            let has_film = self.rough[*piece as usize] * star <= FILM * nu
                && !self.at[i].as_ref().is_some_and(|w| w.is_beyond(nu));
            if has_film && star * self.away[i] < STEEP * nu {
                near[i] = *piece;
            }
        }
        for ((_, a, b, s), spread) in a.cells.inner().zip(spreads) {
            if near[a] == u32::MAX || near[a] != near[b] {
                continue;
            }
            let (x, y) = (self.away[a], self.away[b]);
            let between = s.mean(x, y);
            *spread *= 2.0 * (x * y).powi(2) / (between.powi(3) * (x + y));
        }
    }

    /// Adds to the equation of the value `which` what the last steps in time left in the cells.
    pub fn hold(&self, a: &Around, which: usize, made: &mut [f64], taken: &mut [f64]) {
        let Some((_, old)) = a.time else { return };
        for (i, (made, taken)) in made.iter_mut().zip(taken).enumerate() {
            for (p, w) in self.past.iter().zip(old) {
                let holds = p.density[i] * a.cells.volume[i] * w;
                *taken += holds;
                *made += holds * p.values[which][i];
            }
        }
    }

    /// How fast the stretching `now` of a cell changes with time, 1/s²; nothing in a steady
    /// flow, and before it is known at the last steps.
    pub fn changes(&self, a: &Around, cell: usize, now: &DMat3) -> DMat3 {
        let Some((new, old)) = a.time else {
            return DMat3::ZERO;
        };
        if self.past.is_empty() || !self.past.iter().all(|p| p.stretched.len() > cell) {
            return DMat3::ZERO;
        }
        let past = self.past.iter().zip(old);
        past.fold(*now * new, |sum, (p, w)| sum - p.stretched[cell] * w)
    }
}

/// What the law of a piece of a wall is made of beside the layer itself.
pub(super) struct OfWall {
    /// Of the fluid itself, m²/s, and its density.
    pub nu: f64,
    pub density: f64,
    /// Height of the grains, m.
    pub rough: f64,
    /// The part of `omega` that dies away with itself.
    pub film: f64,
}

impl OfWall {
    /// `omega` in a cell whose middle is `apart` from the wall, 1/s, and the energy made in
    /// it, W/m³. `star`: the velocity that measures the layer, m/s.
    pub fn says<N: Real>(&self, star: N, apart: N) -> [N; 2] {
        let film = N::of(6.0 * self.nu) / (apart * self.film * apart);
        let layer = star / (apart * (BETA_STAR.sqrt() * KAPPA));
        // The cell reaches as far beyond its middle as the wall is before it.
        let across = apart * 2.0;
        // Beyond the film what dies away is counted at the middle, so what is
        // made has to be as well.
        let within = energy_of(across * star / self.nu, star * self.rough / self.nu) / across;
        let makes = within.min(N::of(1.0) / (apart * KAPPA));
        [film.hypot(layer), star.powi(3) * self.density * makes]
    }
}

/// What the wall says of the cells at it.
pub(super) fn wall_cells(
    a: &Around,
    beta: f64,
    friction: &[f64],
    rough: &[f64],
) -> Vec<Option<WallCell>> {
    let mut out: Vec<Option<WallCell>> = vec![None; a.cells.count()];
    let mut weight = vec![0.0; out.len()];
    for (i, c, s) in a.cells.outer() {
        let Some(moves) = a.walls[i] else {
            continue;
        };
        let nu = a.nu(c);
        let star = friction[i].max(1e-12);
        let of = OfWall {
            nu,
            density: a.density[c],
            rough: rough[i],
            film: beta,
        };
        let [omega, makes] = of.says(star, s.apart);
        let past = a.passes(c, a.cells.bounds[i].offset, moves);
        let w = out[c].get_or_insert(WallCell::default());
        w.omega += omega * s.size;
        w.makes += makes * s.size;
        w.star += star * s.size;
        w.apart += s.apart * s.size;
        w.up -= s.unit * s.size;
        w.along += (past - s.unit * past.dot(s.unit)) * s.size;
        weight[c] += s.size;
    }
    for (w, weight) in out.iter_mut().zip(weight) {
        if let Some(w) = w {
            w.omega /= weight;
            w.makes /= weight;
            w.star /= weight;
            w.apart /= weight;
            w.up = w.up.normalize_or_zero();
            w.along = (w.along - w.up * w.along.dot(w.up)).normalize_or_zero();
        }
    }
    out
}
