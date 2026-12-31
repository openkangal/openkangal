// SPDX-License-Identifier: AGPL-3.0-or-later
//! One equation for the added viscosity (Spalart and Allmaras 1992, with the turning of 2012
//! that never vanishes, as the turbulence modeling resource prints it). Made for layers on
//! bodies in a stream.
//!
//! The source has a branch for values below zero. Here none comes up: the equation is taken
//! first order in what the flow carries, and all that takes away stands with the value itself.

use super::layer::Layer;
use super::{bends, strain, usual, Around, Equation, Equations, KAPPA, SHEARED};
use crate::scheme::{Carried, Cells, Edge};

const MADE: f64 = 0.1355;
/// One over the number that divides its spreading.
const SPREADS: f64 = 1.5;
const STEEP: f64 = 0.622;
const TAKEN: f64 = MADE / (KAPPA * KAPPA) + (1.0 + STEEP) * SPREADS;
const FILM: f64 = 7.1 * 7.1 * 7.1;
/// Of a calm stream, over the viscosity of the fluid.
const CALM: f64 = 3.0;
/// The part of new values that is taken in a steady flow, at most.
const RELAX: f64 = 0.6;

pub(super) struct Quick {
    /// m²/s; away from walls the added viscosity over the density.
    value: Carried,
    edges: Vec<Edge>,
    /// Of the fluid itself, m²/s.
    nu: Vec<f64>,
    /// The added viscosity over the density, m²/s, and what stands for `omega`, 1/s.
    added: Vec<f64>,
    rate: Vec<f64>,
}

/// The part of the value that is added viscosity: nothing in the film. `x`: over `nu`.
fn part(x: f64) -> f64 {
    let cube = x * x * x;
    cube / (cube + FILM)
}

/// The value over `nu` that gives this added viscosity over `nu`.
fn value_for(added: f64) -> f64 {
    if added.is_nan() || added <= 0.0 {
        return 0.0;
    }
    // From above, where Newton's steps only come down.
    let mut x = added + FILM.cbrt();
    for _ in 0..40 {
        let cube = x * x * x;
        let own = x * part(x);
        let slope = cube * (cube + 4.0 * FILM) / (cube + FILM).powi(2);
        let next = x - (own - added) / slope;
        if (next - x).abs() <= 1e-14 * x {
            break;
        }
        x = next;
    }
    x
}

/// What makes and takes the value in a cell, by mass.
struct Balance {
    /// m²/s².
    made: f64,
    /// 1/s.
    taken: f64,
}

/// `spins`: how fast the fluid turns, 1/s; `away`: to the wall, m; `bend`: what swirl and bent
/// walls leave of what is made; `slope`: of the value, m/s.
fn balance(n: f64, nu: f64, spins: f64, away: f64, bend: f64, slope: f64) -> Balance {
    let x = n / nu;
    let still = 1.2 * (-0.5 * x * x).exp();
    let near = 1.0 / (KAPPA * away).powi(2);
    let more = n * near * (1.0 - x / (1.0 + x * part(x)));
    // Never nothing, though the second part may be below zero.
    let turns = if more >= -0.7 * spins {
        spins + more
    } else {
        spins + spins * (0.49 * spins + 0.9 * more) / (-0.5 * spins - more)
    };
    let r = match turns > 0.0 {
        true => (n * near / turns).min(10.0),
        false => 10.0,
    };
    let g = r + 0.3 * (r.powi(6) - r);
    let wall = g * (65.0 / (g.powi(6) + 64.0)).powf(1.0 / 6.0);
    let makes = MADE * (bend - still) * turns;
    Balance {
        made: makes.max(0.0) * n + MADE * still * near * n * n + SPREADS * STEEP * slope * slope,
        taken: (-makes).max(0.0) + TAKEN * wall * n / (away * away),
    }
}

impl Quick {
    pub fn new(cells: &Cells, walls: &[bool], two: [Vec<f64>; 2], nu: Vec<f64>) -> Quick {
        let edges: Vec<Edge> = (walls.iter())
            .map(|wall| match wall {
                true => Edge::Value(0.0),
                false => Edge::Enters(0.0),
            })
            .collect();
        let value = values(&two, &nu);
        let [k, omega] = two;
        Quick {
            added: k.iter().zip(&omega).map(|(k, o)| k / o).collect(),
            rate: omega,
            value: Carried::new(cells, &edges, value),
            edges,
            nu,
        }
    }
}

fn values([k, omega]: &[Vec<f64>; 2], nu: &[f64]) -> Vec<f64> {
    let all = k.iter().zip(omega).zip(nu);
    all.map(|((k, o), nu)| nu * value_for(k / o / nu)).collect()
}

impl Equations for Quick {
    fn carried(&self) -> Vec<&Carried> {
        vec![&self.value]
    }

    fn carried_mut(&mut self) -> Vec<&mut Carried> {
        vec![&mut self.value]
    }

    fn values_of(&self, two: [Vec<f64>; 2]) -> Vec<Vec<f64>> {
        vec![values(&two, &self.nu)]
    }

    fn round(&mut self, a: &Around, w: &Layer, viscosity: &mut [f64]) {
        let cells = a.cells;
        let slope = self.value.gradient(cells);
        let bent = w.bends.then(|| bends::quick(a, w));
        let count = cells.count();
        let (mut made, mut taken) = (vec![0.0; count], vec![0.0; count]);
        let mut fixed = vec![None; count];
        for i in 0..count {
            let nu = a.nu(i);
            self.nu[i] = nu;
            let mut spins = bends::turning(&a.turn[i]);
            // Fluid that turns as a whole with its zone turns, but is not sheared: nothing makes
            // eddies there (Dacles-Mariani and others 1995, with their factor of 2).
            if a.frames.get(i).copied().flatten().is_some() {
                spins = (spins + 2.0 * (strain(&a.turn[i]) - spins).min(0.0)).max(0.0);
            }
            let bend = bent.as_ref().map_or(1.0, |b| b[i]);
            let n = self.value.value[i];
            let own = balance(n, nu, spins, w.away[i], bend, slope[i].length());
            let holds = a.density[i] * cells.volume[i];
            made[i] = own.made * holds;
            taken[i] = own.taken * holds;
            // The value is made so that it rises evenly from the wall through the whole layer.
            fixed[i] = (w.at[i].as_ref())
                .filter(|w| w.is_beyond(nu))
                .map(|w| KAPPA * w.star * w.apart);
        }
        w.hold(a, 0, &mut made, &mut taken);
        let of = |i: usize| SPREADS * (a.viscosity[i] + a.density[i] * self.value.value[i]);
        let spread: Vec<f64> = (cells.inner())
            .map(|(_, a, b, s)| s.mean(of(a), of(b)))
            .collect();
        let spread_out: Vec<f64> = (cells.outer().zip(&self.edges))
            .map(|((_, c, _), edge)| match edge {
                Edge::Value(_) if fixed[c].is_none() => SPREADS * a.viscosity[c],
                _ => 0.0,
            })
            .collect();
        let brings: Vec<f64> = (cells.outer())
            .map(|(i, c, _)| {
                let nu = a.nu(c);
                let added = a.brings[0][i] / a.brings[1][i].max(1e-30) / nu;
                nu * value_for(added).max(CALM)
            })
            .collect();
        let relax = match a.time {
            Some(_) => a.relax,
            None => a.relax.min(RELAX),
        };
        let equation = Equation {
            spread: &spread,
            made: &made,
            taken: &taken,
            brings: &brings,
            fixed: Some(&fixed),
            at: Some((&self.edges, &spread_out)),
        };
        equation.solve(&mut self.value, a, relax);
        for (i, n) in self.value.value.iter_mut().enumerate() {
            *n = n.max(0.0);
            self.added[i] = *n * part(*n / self.nu[i]);
            self.rate[i] = (strain(&a.turn[i]) / SHEARED).max(1e-10);
            viscosity[i] = a.density[i] * self.added[i];
        }
    }

    /// What `k` and `omega` would be in a layer with this shear and this viscosity.
    fn two(&self) -> [Vec<f64>; 2] {
        let all = self.added.iter().zip(&self.rate);
        let k = all.map(|(added, rate)| (added * rate).max(1e-14)).collect();
        [k, self.rate.clone()]
    }

    fn rate(&self) -> &[f64] {
        &self.rate
    }

    fn film(&self) -> f64 {
        usual::FILM
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_value_is_found_for_its_viscosity() {
        for x in [1e-3, 0.2, 3.0, 7.1, 60.0, 1e4] {
            let found = value_for(x * part(x));
            assert!((found / x - 1.0).abs() < 1e-9, "{x} {found}");
        }
        assert_eq!(value_for(0.0), 0.0);
        // The added viscosity of a calm stream, 0.21 of that of the fluid.
        assert!((CALM * part(CALM) - 0.210_438).abs() < 1e-6);
    }

    /// In the logarithmic part of a layer the value `0.41 y u*` balances by itself: what is
    /// made, taken and spread there holds each other.
    #[test]
    fn the_layer_at_an_even_wall_balances() {
        let (star, nu) = (1.0, 1e-9);
        let y: f64 = 0.01;
        let n = KAPPA * star * y;
        let b = balance(n, nu, star / (KAPPA * y), y, 1.0, KAPPA * star);
        // The spreading beside the square of the slope: the slope squared once more.
        let spreads = SPREADS * (KAPPA * star).powi(2);
        let left = b.made + spreads - b.taken * n;
        assert!(left.abs() < 1e-3 * b.made, "{left} {}", b.made);
    }
}
