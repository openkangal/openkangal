// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where a layer turns turbulent: a layer over the usual equations that changes how much is
//! made of `k` and how much of it dies away (docs/design/flow-onset.md). The part of the time
//! a place is turbulent is `share`: nearly 0 in a calm layer, 1 in a turbulent one and in the
//! free stream.
//!
//! By four equations: Langtry and Menter 2009. By one more: the form of 2015. Both as the
//! turbulence modeling resource prints them; the pieces of their formulas do not meet exactly,
//! and that is so in the model.

use super::layer::Layer;
use super::{bends, strain, Around, Equation};
use crate::scheme::{Carried, Cells, Edge};
use crate::Onset;
use glam::DVec3;

/// `share` is kept above this; it could not grow back from nothing.
const LEAST: [f64; 2] = [1e-6, 1e-9];
/// A calm layer is so thick over the root of its viscosity times its length over the speed.
const THICK: f64 = 5.0;

/// Its place among the values that are carried, behind `k` and `omega`.
const SHARE: usize = 2;
const NUMBER: usize = 3;

pub(super) struct Turns {
    how: Onset,
    pub share: Carried,
    /// The momentum thickness number at which the layer will turn, carried along from the
    /// stream; only by four equations.
    pub number: Option<Carried>,
    /// The nearest piece of a wall of each cell.
    nearest: Vec<u32>,
    /// The number has no values yet: they need the speed of the stream.
    fresh: bool,
}

/// What it makes of the equation of `k` in each cell.
pub(super) struct Calm {
    /// What is made is multiplied with this, and what dies away with `dies`.
    pub makes: Vec<f64>,
    /// W/m³ made beside it.
    pub adds: Vec<f64>,
    /// The blend of the usual equations is no less than this: calm layers count as near a wall.
    pub near: Vec<f64>,
    /// What is made by shear and turning instead of by shear alone.
    pub by_turning: bool,
}

impl Calm {
    /// Of what dies away the part that is left.
    pub fn dies(&self, cell: usize) -> f64 {
        self.makes[cell].clamp(0.1, 1.0)
    }
}

/// The stir of a flow in % of its speed.
fn stir(k: f64, speed: f64) -> f64 {
    100.0 * (2.0 / 3.0 * k).sqrt() / speed.max(1e-12)
}

/// The number at which a layer turns whose stream is stirred so, %, while it neither speeds up
/// nor slows down.
fn turns_even(stir: f64) -> f64 {
    let t = stir.max(0.027);
    match t <= 1.3 {
        true => 1173.51 - 589.428 * t + 0.2196 / (t * t),
        false => 331.50 * (t - 0.5658).powf(-0.671),
    }
}

/// Over that what a stream that speeds up or slows down makes of it.
fn hurried(stir: f64, m: f64) -> f64 {
    let (t, m) = (stir.max(0.027), m.clamp(-0.1, 0.1));
    match m <= 0.0 {
        true => {
            let sum = 12.986 * m + 123.66 * m * m + 405.689 * m * m * m;
            1.0 + sum * (-(t / 1.5).powf(1.5)).exp()
        }
        false => 1.0 + 0.275 * (1.0 - (-35.0 * m).exp()) * (-t / 0.5).exp(),
    }
}

/// `speeds_up`: `nu / U² dU/dl`, how fast the stream speeds up on its way.
pub(super) fn turns_at(stir: f64, speeds_up: f64) -> f64 {
    let even = turns_even(stir);
    let mut number = even;
    if speeds_up != 0.0 {
        for _ in 0..10 {
            let new = even * hurried(stir, number * number * speeds_up);
            number = 0.5 * (number + new);
        }
    }
    number.max(20.0)
}

/// The number at which fluctuations begin to grow in the layer.
fn begins_at(q: f64) -> f64 {
    match q <= 1870.0 {
        true => {
            -3.96035 + q * (1.012_065_6 + q * (-8.6823e-4 + q * (6.965_06e-7 - q * 1.741_05e-10)))
        }
        false => q - (593.11 + 0.482 * (q - 1870.0)),
    }
}

/// How quickly it turns then.
fn haste(q: f64) -> f64 {
    match q {
        q if q < 400.0 => 39.8189 - 0.011_927 * q - 1.325_67e-4 * q * q,
        q if q < 596.0 => 263.404 - 1.239_39 * q + 1.945_48e-3 * q * q - 1.016_95e-6 * q * q * q,
        q if q < 1200.0 => 0.5 - 3.0e-4 * (q - 596.0),
        _ => 0.3188,
    }
}

/// The number at which fluctuations begin to grow, by the one equation more; `stir` as seen in
/// the place itself, %; `m`: how the stream speeds up there.
fn begins_in_place(stir: f64, m: f64) -> f64 {
    let m = m.clamp(-1.0, 1.0);
    let by = match m >= 0.0 {
        true => (1.0 + 14.68 * m).min(1.5),
        false => (1.0 - 7.34 * m).min(3.0),
    };
    100.0 + 1000.0 * (-stir.min(100.0) * by.max(0.0)).exp()
}

/// One cell as the equations see it, all over the density.
struct Seen {
    k: f64,
    omega: f64,
    nu: f64,
    /// Rates of shear and of turning, 1/s.
    sheared: f64,
    spins: f64,
    away: f64,
    speed: f64,
    share: f64,
}

impl Seen {
    /// The number of the shear, and the added viscosity over that of the fluid.
    fn numbers(&self) -> [f64; 2] {
        let square = self.away * self.away;
        [
            square * self.sheared / self.nu,
            self.k / (self.omega * self.nu),
        ]
    }

    /// `omega d² / nu`.
    fn rate(&self) -> f64 {
        self.omega * self.away * self.away / self.nu
    }
}

/// What is made of a value and what dies of it for each of it, 1/s.
struct Source {
    made: f64,
    taken: f64,
}

struct Four {
    share: Source,
    number: Source,
    makes: f64,
}

/// `q`: the number; `even`: the one the stream says here.
fn four(h: &Seen, q: f64, even: f64) -> Four {
    let [shear, stirs] = h.numbers();
    let begins = begins_at(q);
    let first = shear / (2.193 * begins);
    let on = first.max(first.powi(4)).min(2.0) - (1.0 - (stirs / 2.5).powi(3)).max(0.0);
    let rate = h.rate();
    let film = (-(rate / 200.0).powi(2)).exp();
    let haste = haste(q) * (1.0 - film) + 40.0 * film;
    let grows = haste * 2.0 * h.sheared * (h.share * on.max(0.0)).sqrt();
    let falls = 0.06 * h.spins * (-(stirs / 4.0).powi(4)).exp();
    // Within a layer the number is that of the stream outside of it.
    let square = h.speed.max(1e-9).powi(2);
    let thick = (375.0 * h.spins * h.nu * q * h.away / square).max(1e-30);
    let wake = (-(rate / 1e5).powi(2)).exp();
    let inside = (wake * (-(h.away / thick).powi(4)).exp())
        .max(1.0 - ((50.0 * h.share - 1.0) / 49.0).powi(2))
        .min(1.0);
    let follows = 0.03 * square / (500.0 * h.nu) * (1.0 - inside);
    // Over a bubble it turns at once.
    let bubble =
        (2.0 * (shear / (3.235 * begins) - 1.0).max(0.0) * (-(stirs / 20.0).powi(4)).exp())
            .min(2.0)
            * inside;
    Four {
        share: Source {
            made: grows + falls * h.share,
            taken: grows + falls * 50.0 * h.share,
        },
        number: Source {
            made: follows * even,
            taken: follows,
        },
        makes: h.share.max(bubble),
    }
}

struct One {
    share: Source,
    /// m²/s³.
    adds: f64,
}

/// `m`: how the stream speeds up, by the layer itself; `added`: m²/s.
fn one(h: &Seen, m: f64, added: f64) -> One {
    let [shear, stirs] = h.numbers();
    let begins = begins_in_place(stir(h.k, h.omega * h.away), m);
    let on = (shear / (2.2 * begins)).min(2.0) - (1.0 - (stirs / 3.5).powi(3)).max(0.0);
    let grows = 100.0 * h.sheared * on.max(0.0) * h.share;
    let falls = 0.06 * h.spins * (-(stirs / 2.0).powi(4)).exp();
    let adds = 5.0
        * (h.share - 0.2).max(0.0)
        * (1.0 - h.share)
        * (shear / 2420.0 - 1.0).clamp(0.0, 3.0)
        * (3.0 * h.nu - added).max(0.0)
        * h.sheared
        * h.spins;
    One {
        share: Source {
            made: grows + falls * h.share,
            taken: grows + falls * 50.0 * h.share,
        },
        adds,
    }
}

/// The blend of the usual equations is no less in a layer: else `k` would turn to the constants
/// of the free stream in the middle of a calm one.
fn near_wall(away: f64, k: f64, nu: f64) -> f64 {
    (-(away * k.sqrt() / (120.0 * nu)).powi(8)).exp()
}

/// Is the wall there calm, and the place within its layer? `at`: the nearest place of a wall.
fn is_calm(how: &Onset, at: DVec3, (away, nu, speed): (f64, f64, f64)) -> bool {
    let Onset::At { from, toward, calm } = how else {
        return false;
    };
    let on_way = (at - *from).dot(toward.normalize_or_zero());
    let within = 3.0 * THICK * (nu * on_way.max(0.0) / speed.max(1e-12)).sqrt();
    on_way < *calm && away < within
}

impl Turns {
    /// `None`: all is turbulent.
    pub fn new(cells: &Cells, how: Onset, nearest: Vec<u32>) -> Option<Turns> {
        if how == Onset::Everywhere {
            return None;
        }
        let none = vec![Edge::Enters(0.0); cells.bounds.len()];
        let all = |v: f64| Carried::new(cells, &none, vec![v; cells.count()]);
        Some(Turns {
            how,
            share: all(1.0),
            number: (how == Onset::ByStream).then(|| all(0.0)),
            nearest,
            fresh: true,
        })
    }

    fn seen(&self, i: usize, a: &Around, w: &Layer, k: &[f64], omega: &[f64]) -> Seen {
        Seen {
            k: k[i],
            omega: omega[i],
            nu: a.nu(i),
            sheared: strain(&a.turn[i]),
            spins: bends::turning(&a.turn[i]),
            away: w.away[i],
            speed: a.u[i].length(),
            share: self.share.value[i],
        }
    }

    /// Out of the nearest wall, and the place on it.
    fn wall(&self, i: usize, a: &Around) -> Option<(DVec3, DVec3)> {
        let piece = self.nearest[i] as usize;
        let (b, s) = (a.cells.bounds.get(piece)?, a.cells.bound.get(piece)?);
        Some((-s.unit, a.cells.centre[b.cell as usize] + b.offset))
    }

    /// One round of its own equations. `added`: the viscosity of the last one, Pa s.
    pub fn round(
        &mut self,
        a: &Around,
        w: &Layer,
        (k, omega): (&[f64], &[f64]),
        added: &[f64],
    ) -> Calm {
        let n = a.cells.count();
        let mut calm = Calm {
            makes: vec![1.0; n],
            adds: vec![0.0; n],
            near: (0..n)
                .map(|i| near_wall(w.away[i], k[i], a.nu(i)))
                .collect(),
            by_turning: self.how == Onset::InPlace,
        };
        match self.how {
            Onset::Everywhere => {}
            Onset::At { .. } => {
                for i in 0..n {
                    let here = (w.away[i], a.nu(i), a.u[i].length());
                    let wall = self.wall(i, a);
                    let still = wall.is_some_and(|(_, at)| is_calm(&self.how, at, here));
                    calm.makes[i] = f64::from(u8::from(!still));
                    self.share.value[i] = calm.makes[i];
                }
            }
            Onset::ByStream => self.by_stream(a, w, (k, omega), added, &mut calm),
            Onset::InPlace => self.in_place(a, w, (k, omega), added, &mut calm),
        }
        calm
    }

    fn by_stream(
        &mut self,
        a: &Around,
        w: &Layer,
        (k, omega): (&[f64], &[f64]),
        added: &[f64],
        calm: &mut Calm,
    ) {
        let n = a.cells.count();
        // What the stream says in each place: how fast it speeds up along its way, too.
        let even: Vec<f64> = (0..n)
            .map(|i| {
                let (u, speed) = (a.u[i], a.u[i].length().max(1e-9));
                let on_way = u.dot(a.turn[i] * u) / (speed * speed);
                turns_at(stir(k[i], speed), a.nu(i) * on_way / (speed * speed))
            })
            .collect();
        if std::mem::take(&mut self.fresh) {
            if let Some(q) = &mut self.number {
                q.value.clone_from(&even);
            }
        }
        let q = match &self.number {
            Some(q) => q.value.clone(),
            None => return,
        };
        let (mut share, mut number) = (Sources::new(n), Sources::new(n));
        for i in 0..n {
            let own = four(&self.seen(i, a, w, k, omega), q[i], even[i]);
            let holds = a.density[i] * a.cells.volume[i];
            share.put(i, &own.share, holds);
            number.put(i, &own.number, holds);
            calm.makes[i] = own.makes;
        }
        let brings: Vec<f64> = (a.cells.bounds.iter().zip(&a.brings[0]))
            .map(|(b, k)| {
                let speed = a.u[b.cell as usize].length();
                turns_at(stir(*k, speed), 0.0)
            })
            .collect();
        if let Some(own) = &mut self.number {
            let spreads = |i: usize| 2.0 * (a.viscosity[i] + added[i]);
            number.solve(own, a, w, NUMBER, (&spreads, &brings));
            own.value.iter_mut().for_each(|v| *v = v.max(20.0));
        }
        self.follow_share(a, w, share, added, LEAST[0]);
    }

    fn in_place(
        &mut self,
        a: &Around,
        w: &Layer,
        (k, omega): (&[f64], &[f64]),
        added: &[f64],
        calm: &mut Calm,
    ) {
        let n = a.cells.count();
        let mut share = Sources::new(n);
        for i in 0..n {
            let h = self.seen(i, a, w, k, omega);
            let slope = (self.wall(i, a)).map_or(0.0, |(up, _)| up.dot(a.turn[i] * up));
            let m = -7.57e-3 * slope * h.away * h.away / h.nu + 0.0128;
            let own = one(&h, m, added[i] / a.density[i]);
            share.put(i, &own.share, a.density[i] * a.cells.volume[i]);
            calm.makes[i] = h.share;
            calm.adds[i] = own.adds * a.density[i];
        }
        self.follow_share(a, w, share, added, LEAST[1]);
    }

    fn follow_share(&mut self, a: &Around, w: &Layer, of: Sources, added: &[f64], least: f64) {
        let brings = vec![1.0; a.cells.bounds.len()];
        let spreads = |i: usize| a.viscosity[i] + added[i];
        of.solve(&mut self.share, a, w, SHARE, (&spreads, &brings));
        let all = self.share.value.iter_mut();
        all.for_each(|v| *v = v.clamp(least, 1.0));
    }
}

/// By cell what is made of a value and what is taken.
struct Sources {
    made: Vec<f64>,
    taken: Vec<f64>,
}

impl Sources {
    fn new(count: usize) -> Sources {
        Sources {
            made: vec![0.0; count],
            taken: vec![0.0; count],
        }
    }

    fn put(&mut self, i: usize, own: &Source, holds: f64) {
        self.made[i] = own.made * holds;
        self.taken[i] = own.taken * holds;
    }

    /// `spreads`: Pa s, by cell; `brings`: what flows in has.
    fn solve(
        mut self,
        field: &mut Carried,
        a: &Around,
        w: &Layer,
        which: usize,
        (spreads, brings): (&dyn Fn(usize) -> f64, &[f64]),
    ) {
        w.hold(a, which, &mut self.made, &mut self.taken);
        let spread: Vec<f64> = (a.cells.inner())
            .map(|(_, a, b, s)| s.mean(spreads(a), spreads(b)))
            .collect();
        let equation = Equation {
            spread: &spread,
            made: &self.made,
            taken: &self.taken,
            brings,
            fixed: None,
            at: None,
        };
        equation.solve_as(field, a, a.relax, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The formulas against numbers worked out apart from them.
    #[test]
    fn the_numbers_at_which_a_layer_turns() {
        let near = |a: f64, b: f64| assert!((a / b - 1.0).abs() < 2e-5, "{a} {b}");
        for (stir, turns, begins, hastes, in_place) in [
            (0.1, 1136.527, 756.805, 0.3378, 987.994),
            (0.5, 879.674, 584.335, 0.4149, 652.141),
            (1.0, 584.302, 409.619, 0.5628, 404.860),
            (3.0, 182.490, 155.857, 33.2275, 128.333),
            (6.0, 106.465, 94.766, 37.0465, 100.803),
        ] {
            let q = turns_at(stir, 0.0);
            near(q, turns);
            near(begins_at(q), begins);
            assert!((haste(q) - hastes).abs() < 1e-4, "{}", haste(q));
            near(begins_in_place(stir, 0.0128), in_place);
        }
        let hurried = |m: f64| 584.302 * hurried(1.0, m);
        near(hurried(-0.05), 451.788);
        near(hurried(0.05), 602.269);
    }

    #[test]
    fn a_line_on_the_wall_parts_calm_from_turbulent() {
        let how = Onset::At {
            from: DVec3::ZERO,
            toward: DVec3::X,
            calm: 0.4,
        };
        let calm = |x: f64, away: f64| is_calm(&how, DVec3::X * x, (away, 1e-5, 10.0));
        // 3 times 5 sqrt(1e-5 · 0.2 / 10) are 6.7 mm.
        assert!(calm(0.2, 0.005) && !calm(0.2, 0.01) && !calm(0.5, 0.001));
    }

    #[test]
    fn a_turbulent_layer_stays_and_a_calm_one_stays() {
        let mut h = Seen {
            k: 1e-6,
            omega: 100.0,
            nu: 1e-5,
            sheared: 1000.0,
            spins: 1000.0,
            away: 1e-3,
            speed: 10.0,
            share: 1.0,
        };
        // Little shear and nothing stirs: what is left of the share dies away.
        let own = four(&h, 800.0, 800.0);
        assert!(own.share.taken * h.share > own.share.made);
        // The same far thicker, and stirred.
        (h.away, h.k, h.share) = (2e-2, 1.0, 0.5);
        let own = four(&h, 800.0, 800.0);
        assert!(own.share.made > own.share.taken * h.share);
        assert!((own.makes - 0.5).abs() < 1e-12);
    }
}
