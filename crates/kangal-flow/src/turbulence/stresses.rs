// SPDX-License-Identifier: AGPL-3.0-or-later
//! One equation for each of the six stresses, and `omega`: turning, bending and corners come
//! in by themselves (Speziale, Sarkar and Gatski 1991 away from walls, Launder, Reece and Rodi
//! 1975 at them, as the turbulence modeling resource joins them).

use super::layer::{Layer, WallCell};
use super::{bends, usual, Around, Equation, Equations, BETA_STAR, SHEARED};
use crate::scheme::{Carried, Cells, Edge};
use glam::{DMat3, DVec3};

/// The part of new values that is taken in a steady flow, at most.
const RELAX: f64 = 0.5;
/// The stresses of an even layer along it, square to its wall, across, and its shear, over k.
const LAYER: [f64; 4] = [0.948, 0.398, 0.654, 0.314];
const LEAST: f64 = 1e-14;

/// The factors, those at a wall blended with those outside.
#[derive(Clone, Copy)]
struct Factors {
    alpha: f64,
    beta: f64,
    sigma: f64,
    cross: f64,
    /// Of the slow and of the fast part of the return to evenness.
    slow: [f64; 3],
    fast: [f64; 4],
    spreads: f64,
}

const AT_WALL: Factors = Factors {
    alpha: 0.5556,
    beta: 0.075,
    sigma: 0.5,
    cross: 0.0,
    slow: [1.8, 0.0, 0.0],
    fast: [0.8, 0.0, 0.970_909, 0.578_182],
    spreads: 0.0675,
};
const OUTSIDE: Factors = Factors {
    alpha: 0.44,
    beta: 0.0828,
    sigma: 0.856,
    cross: 1.712,
    slow: [1.7, 0.9, 1.05],
    fast: [0.8, 0.65, 0.625, 0.2],
    spreads: 0.22,
};

impl Factors {
    /// `near`: 1 at a wall, 0 outside.
    fn at(near: f64) -> Factors {
        let mix = |a: f64, b: f64| a * near + b * (1.0 - near);
        let (w, o) = (&AT_WALL, &OUTSIDE);
        Factors {
            alpha: mix(w.alpha, o.alpha),
            beta: mix(w.beta, o.beta),
            sigma: mix(w.sigma, o.sigma),
            cross: mix(w.cross, o.cross),
            slow: [0, 1, 2].map(|i| mix(w.slow[i], o.slow[i])),
            fast: [0, 1, 2, 3].map(|i| mix(w.fast[i], o.fast[i])),
            spreads: mix(w.spreads, o.spreads),
        }
    }
}

/// xx, yy, zz, xy, xz, yz.
pub(super) fn parts(m: &DMat3) -> [f64; 6] {
    [
        m.x_axis.x, m.y_axis.y, m.z_axis.z, m.x_axis.y, m.x_axis.z, m.y_axis.z,
    ]
}

fn matrix([xx, yy, zz, xy, xz, yz]: [f64; 6]) -> DMat3 {
    DMat3::from_cols(
        DVec3::new(xx, xy, xz),
        DVec3::new(xy, yy, yz),
        DVec3::new(xz, yz, zz),
    )
}

/// What of the stresses is made by the flow, m²/s³.
fn makes(r: &DMat3, turn: &DMat3) -> DMat3 {
    (*r * turn.transpose() + *turn * *r) * -1.0
}

/// The change of the stresses `r` beside carrying and spreading: what is made, m²/s³, and
/// what is taken in proportion to them, 1/s.
fn change(r: &DMat3, omega: f64, turn: &DMat3, f: &Factors) -> (DMat3, f64) {
    let k = (0.5 * bends::trace(r)).max(LEAST);
    let own = makes(r, turn);
    let made = 0.5 * bends::trace(&own);
    let dies = BETA_STAR * k * omega;
    let a = bends::traceless(*r * (1.0 / k));
    let s = bends::traceless(bends::stretch(turn));
    let w = (*turn - turn.transpose()) * 0.5;
    let [square, across] = [a * a, a * s].map(|m| bends::trace(&m));
    let even = |v: f64| DMat3::from_diagonal(DVec3::splat(v));
    let returns = f.slow[0] * dies + f.slow[1] * made.max(0.0);
    let load = own + even(2.0 / 3.0 * (returns - dies)) - a * (f.slow[1] * made.min(0.0))
        + (a * a - even(square / 3.0)) * (f.slow[2] * dies)
        + s * ((f.fast[0] - f.fast[1] * square.max(0.0).sqrt()) * k)
        + (a * s + s * a - even(2.0 / 3.0 * across)) * (f.fast[2] * k)
        + (w * a - a * w) * (f.fast[3] * k);
    (load, returns / k)
}

/// No stress along itself below zero, and none across larger than both allow.
fn possible(mut r: [f64; 6]) -> [f64; 6] {
    (r[..3].iter_mut()).for_each(|v| *v = v.max(LEAST));
    for (to, [a, b]) in [(3, [0, 1]), (4, [0, 2]), (5, [1, 2])] {
        let most = (r[a] * r[b]).sqrt();
        r[to] = r[to].clamp(-most, most);
    }
    r
}

/// The stresses of an even layer, m²/s², in a cell at a wall; nothing within the film.
fn at_wall(w: &WallCell, nu: f64) -> [f64; 6] {
    if !w.is_beyond(nu) {
        return [0.0; 6];
    }
    let k = w.star * w.star / SHEARED;
    let (along, up) = (w.along, w.up);
    let across = along.cross(up);
    let pair = |a: DVec3, b: DVec3| DMat3::from_cols(a * b.x, a * b.y, a * b.z);
    let r =
        pair(along, along) * LAYER[0] + pair(up, up) * LAYER[1] + pair(across, across) * LAYER[2]
            - (pair(along, up) + pair(up, along)) * LAYER[3];
    parts(&(r * k))
}

pub(super) struct Stresses {
    omega: Carried,
    r: [Carried; 6],
    /// Begun from `k` and `omega` alone: the first round puts the stresses in that belong to
    /// them.
    fresh: bool,
}

/// `omega` and the six stresses of a turbulence without any way.
fn even([k, omega]: [Vec<f64>; 2]) -> Vec<Vec<f64>> {
    let straight: Vec<f64> = k.iter().map(|k| 2.0 / 3.0 * k).collect();
    let none = vec![0.0; k.len()];
    let mut out = vec![omega];
    out.extend([&straight, &straight, &straight, &none, &none, &none].map(Vec::clone));
    out
}

impl Stresses {
    pub fn new(cells: &Cells, two: [Vec<f64>; 2]) -> Stresses {
        let edges = vec![Edge::Enters(0.0); cells.bounds.len()];
        let [k, omega] = two;
        let one = |i: usize| {
            let part = if i < 3 { 2.0 / 3.0 } else { 0.0 };
            let value = k.iter().map(|k| part * k).collect();
            Carried::new(cells, &edges, value)
        };
        Stresses {
            r: [0, 1, 2, 3, 4, 5].map(one),
            omega: Carried::new(cells, &edges, omega),
            fresh: true,
        }
    }

    fn parts(&self, cell: usize) -> [f64; 6] {
        [0, 1, 2, 3, 4, 5].map(|i| self.r[i].value[cell])
    }

    fn put(&mut self, cell: usize, parts: [f64; 6]) {
        for (field, v) in self.r.iter_mut().zip(parts) {
            field.value[cell] = v;
        }
    }

    fn energy(&self, cell: usize) -> f64 {
        let sum: f64 = self.r[..3].iter().map(|r| r.value[cell]).sum();
        (0.5 * sum).max(LEAST)
    }

    /// As the added viscosity of `k` and `omega` would have them.
    fn begin(&mut self, a: &Around) {
        for (i, turn) in a.turn.iter().enumerate() {
            let k = self.energy(i);
            let s = bends::traceless(bends::stretch(turn));
            // No more than leaves them possible.
            let nu = (k / self.omega.value[i]).min(SHEARED * k / super::strain(turn).max(1e-30));
            let r = DMat3::from_diagonal(DVec3::splat(2.0 / 3.0 * k)) - s * (2.0 * nu);
            self.put(i, possible(parts(&r)));
        }
        self.fresh = false;
    }

    fn factors(&self, i: usize, a: &Around, away: f64, cross: f64) -> Factors {
        let (k, omega) = (self.energy(i), self.omega.value[i]);
        let length = k.sqrt() / (BETA_STAR * omega * away);
        let film = 500.0 * a.nu(i) / (omega * away * away);
        let beside = (1.712 / omega * cross.max(0.0)).max(1e-20);
        let far = 4.0 * 0.856 * k / (beside * away * away);
        Factors::at(length.max(film).min(far).powi(4).tanh())
    }
}

impl Equations for Stresses {
    fn carried(&self) -> Vec<&Carried> {
        std::iter::once(&self.omega).chain(&self.r).collect()
    }

    fn carried_mut(&mut self) -> Vec<&mut Carried> {
        std::iter::once(&mut self.omega)
            .chain(&mut self.r)
            .collect()
    }

    fn values_of(&self, two: [Vec<f64>; 2]) -> Vec<Vec<f64>> {
        even(two)
    }

    fn round(&mut self, a: &Around, w: &Layer, viscosity: &mut [f64]) {
        if self.fresh {
            self.begin(a);
        }
        let cells = a.cells;
        let count = cells.count();
        let relax = match a.time {
            Some(_) => a.relax,
            None => a.relax.min(RELAX),
        };
        let slopes: Vec<Vec<DVec3>> = self.r.iter().map(|r| r.gradient(cells)).collect();
        let slope = self.omega.gradient(cells);
        let holds = |i: usize| a.density[i] * cells.volume[i];

        // How omega goes on.
        let mut factors = Vec::with_capacity(count);
        let (mut made, mut taken) = (vec![0.0; count], vec![0.0; count]);
        for i in 0..count {
            let (k, omega) = (self.energy(i), self.omega.value[i]);
            let energy = (slopes[0][i] + slopes[1][i] + slopes[2][i]) * 0.5;
            let cross = energy.dot(slope[i]);
            let f = self.factors(i, a, w.away[i], cross);
            let makes = 0.5 * bends::trace(&makes(&matrix(self.parts(i)), &a.turn[i]));
            made[i] = holds(i)
                * (f.alpha * omega / k * makes.max(0.0) + f.cross / omega * cross.max(0.0));
            taken[i] = holds(i) * f.beta * omega;
            factors.push(f);
        }
        w.hold(a, 0, &mut made, &mut taken);
        let mut fixed = w.omegas();
        let still = w.film(a, &mut fixed);
        let of = |i: usize| a.viscosity[i] + factors[i].sigma * viscosity[i];
        let spread: Vec<f64> = (cells.inner())
            .map(|(_, a, b, s)| s.mean(of(a), of(b)))
            .collect();
        let equation = Equation {
            spread: &spread,
            made: &made,
            taken: &taken,
            brings: &a.brings[1],
            fixed: Some(&fixed),
            at: None,
        };
        equation.solve(&mut self.omega, a, relax);
        (self.omega.value.iter_mut()).for_each(|v| *v = v.max(1e-10));

        // Then the stresses, all with one matrix.
        let mut loads: [Vec<f64>; 6] = std::array::from_fn(|_| vec![0.0; count]);
        for i in 0..count {
            let r = matrix(self.parts(i));
            let (mut load, mut part) = change(&r, self.omega.value[i], &a.turn[i], &factors[i]);
            // What stands still for a cell that turns has stresses that turn with it. The same
            // is added on both sides, so that the rounds come to rest.
            if let Some(axis) = a.frames.get(i).copied().flatten() {
                let (by, holds) = (bends::crossed(axis.rate), 2.0 * axis.rate.length());
                load += r * holds - by * r - r * by.transpose();
                part += holds;
            }
            for (all, v) in loads.iter_mut().zip(parts(&load)) {
                all[i] = v * holds(i);
            }
            taken[i] = part * holds(i);
        }
        // They spread the faster the stronger they are along that way: what goes square to a
        // face stands in the matrix, the rest in the load.
        let spreads = |i: usize| {
            matrix(self.parts(i))
                * (a.density[i] * factors[i].spreads / (BETA_STAR * self.omega.value[i]))
        };
        let mut spread = Vec::with_capacity(cells.faces.len());
        for (i, from, to, s) in cells.inner() {
            let unit = cells.faces[i].area / s.size;
            let along = s.mean(spreads(from), spreads(to)) * unit;
            let square = along.dot(unit).max(0.0);
            spread.push(s.mean(a.viscosity[from], a.viscosity[to]) + square);
            let aside = (along - unit * along.dot(unit)) * s.size;
            for (load, slopes) in loads.iter_mut().zip(&slopes) {
                let passes = aside.dot(s.mean(slopes[from], slopes[to]));
                load[from] += passes;
                load[to] -= passes;
            }
        }
        let known: Vec<Option<[f64; 6]>> = (w.at.iter().enumerate())
            .map(|(i, own)| match own {
                Some(own) => Some(at_wall(own, a.nu(i))),
                None => (still.as_ref()).and_then(|s| s[i]).map(|_| [0.0; 6]),
            })
            .collect();
        let straight: Vec<f64> = a.brings[0].iter().map(|k| 2.0 / 3.0 * k).collect();
        let none = vec![0.0; straight.len()];
        let only = taken;
        for (which, load) in loads.iter_mut().enumerate() {
            let mut taken = only.clone();
            w.hold(a, which + 1, load, &mut taken);
            let fixed: Vec<Option<f64>> = known.iter().map(|k| k.map(|k| k[which])).collect();
            let equation = Equation {
                spread: &spread,
                made: load,
                taken: &taken,
                brings: if which < 3 { &straight } else { &none },
                fixed: Some(&fixed),
                at: None,
            };
            equation.solve(&mut self.r[which], a, relax);
        }
        for i in 0..count {
            self.put(i, possible(self.parts(i)));
            viscosity[i] = a.density[i] * self.energy(i) / self.omega.value[i];
        }
    }

    fn two(&self) -> [Vec<f64>; 2] {
        let k = (0..self.omega.value.len()).map(|i| self.energy(i));
        [k.collect(), self.omega.value.clone()]
    }

    fn rate(&self) -> &[f64] {
        &self.omega.value
    }

    fn film(&self) -> f64 {
        usual::FILM
    }

    fn stresses(&self) -> Vec<DMat3> {
        (0..self.omega.value.len())
            .map(|i| matrix(self.parts(i)))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Even shear, followed until its shape stands: the stresses over twice k less a third,
    /// and what is made over what dies away, from a computation written apart from this one.
    #[test]
    fn even_shear_takes_the_shape_worked_out_before() {
        let turn = DMat3::from_cols(DVec3::ZERO, DVec3::X, DVec3::ZERO);
        for (near, shape, made) in [
            (0.0, [0.2216, -0.1485, -0.0731, -0.1640], 2.0908),
            (1.0, [0.1407, -0.1344, -0.0063, -0.1568], 1.4999),
        ] {
            let f = Factors::at(near);
            let mut r = DMat3::from_diagonal(DVec3::splat(2.0 / 3.0));
            let mut omega = 1.0;
            let step = 1e-3;
            for _ in 0..200_000 {
                let k = 0.5 * bends::trace(&r);
                let makes = 0.5 * bends::trace(&makes(&r, &turn));
                let (load, part) = change(&r, omega, &turn, &f);
                r += (load - r * part) * step;
                omega += step * (f.alpha * omega * makes / k - f.beta * omega * omega);
                // Only the shape counts: k itself grows without end.
                r = r * (1.0 / k);
            }
            let k = 0.5 * bends::trace(&r);
            let own = parts(&r).map(|v| 0.5 * v / k);
            for (own, exact) in [own[0], own[1], own[2]].iter().zip(&shape) {
                assert!((own - 1.0 / 3.0 - exact).abs() < 1e-3, "{own} {exact}");
            }
            assert!((own[3] - shape[3]).abs() < 1e-3, "{}", own[3]);
            let ratio = 0.5 * bends::trace(&makes(&r, &turn)) / (BETA_STAR * k * omega);
            assert!((ratio - made).abs() < 2e-3, "{ratio} {made}");
        }
    }

    #[test]
    fn stresses_stay_possible() {
        let r = possible([1.0, -0.5, 4.0, 3.0, -3.0, 0.1]);
        assert_eq!(r[1], LEAST);
        assert_eq!(r[4], -2.0);
        assert!(r[3] <= 1e-6 && r[5] <= 1e-6);
    }
}
