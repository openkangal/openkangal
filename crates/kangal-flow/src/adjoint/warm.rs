// SPDX-License-Identifier: AGPL-3.0-or-later
//! The temperature a settled flow carries, gone through backwards (docs/design/adjoint-flow.md,
//! "Heat"). The flow does not feel it, so the weights of its balances come first, by themselves;
//! what they say of the mass flows, the eddies and the friction of walls goes on into the
//! equations of the flow.
//!
//! The balances are those of `scheme/carry.rs` when nothing changes any more, written once for
//! plain numbers and for ones that carry their slopes.

use super::back::Seeds;
use super::settled::Settled;
use crate::linear::{gcr, Goal, Matrix, Multigrid, Pattern};
use crate::scheme::{Cells, Edge, Gradient};
use crate::solve::Near;
use crate::turbulence::{temperature_law, Dual, Real};
use crate::{FlowError, Fluid, Watch};
use glam::DVec3;

/// See `heat::TURBULENT_PRANDTL`.
const TURBULENT_PRANDTL: f64 = 0.85;
/// The balances hold when this part of the heat at work is left of them.
const CALM: f64 = 1e-3;
/// The weights are found when this part of the start is left.
const ENOUGH: f64 = 1e-8;
const ROUNDS: usize = 200;
const KEPT: usize = 30;
/// The temperature of a wall with a film hangs on the gradients, and these on it: gone round at
/// most so often, each time with a part of it.
const TURNS: usize = 30;

/// What a face hangs on: both temperatures, what centres beside it add, the step on from
/// upstream, the lowest and highest value there, the flow as each cell sees it, how well it
/// lets heat through, and how far it is on the way.
const FACE: usize = 10;
/// A piece of the boundary: the temperature of its cell, what lies between that and the place
/// square to the piece, how well it lets heat through, its size, and the lowest and highest
/// value there.
const PIECE: usize = 6;

pub(super) struct Warmth {
    pub t: Vec<f64>,
    /// On the pieces of the boundary.
    pub at: Vec<f64>,
    pub grad: Vec<DVec3>,
    pub gradient: Gradient,
    pub edges: Vec<Edge>,
    pub brings: Vec<f64>,
    pub capacity: f64,
    /// Of the fluid alone, W/(m K).
    pub conducts: f64,
    /// At each piece, with its slopes with the speed past it and with its distance.
    pub spread_at: Vec<[f64; 3]>,
    /// W made in each cell.
    pub made: Vec<f64>,
    /// The lowest and highest value around each cell, and where it stands.
    around: Vec<[(f64, Near); 2]>,
    pattern: std::sync::Arc<Pattern>,
}

/// How a result changes with the temperature on the boundary, with the heat that enters by each
/// piece, and with its size alone.
#[derive(Clone, Debug, Default)]
pub(super) struct WarmSeeds {
    pub at: Vec<f64>,
    pub heat: Vec<f64>,
    pub size: Vec<f64>,
}

/// How the weighted sum changes with what lies between the temperatures and their balances.
pub(super) struct WarmBack {
    pub t: Vec<f64>,
    pub grad: Vec<DVec3>,
    /// By face, in the order of its numbers from the third on, without the lowest and highest.
    pub faces: Vec<[f64; 6]>,
    /// By piece: with what lies between, with how it lets heat through, and with its size.
    pub pieces: Vec<[f64; 3]>,
}

/// A correction no larger than what it corrects.
fn within<R: Real>(aside: R, direct: R) -> R {
    let most = if direct.v() < 0.0 { -direct } else { direct };
    if aside.v() > most.v() {
        most
    } else if aside.v() < -most.v() {
        -most
    } else {
        aside
    }
}

/// `scheme::carry::carried`.
fn carried_on<R: Real>([up, down]: [R; 2], along: R, part: R, [low, high]: [R; 2]) -> R {
    let change = down - up;
    let before = along * 2.0 - change;
    if change.v() * before.v() <= 0.0 {
        return R::of(0.0);
    }
    let more = part * 2.0 * before * change / (before + change);
    if change.v() > 0.0 {
        Real::min(Real::min(more, change), up - low)
    } else {
        Real::max(Real::max(more, change), up - high)
    }
}

/// What the balances of both cells of a face have of it, W out of the cell.
fn of_face<R: Real>(n: [R; FACE]) -> [R; 2] {
    let [a, b, aside, along, low, high, seen_a, seen_b, wide, part] = n;
    let none = R::of(0.0);
    let passes = if seen_a.v() * seen_b.v() <= 0.0 {
        none
    } else if seen_a.v().abs() < seen_b.v().abs() {
        seen_a
    } else {
        seen_b
    };
    let across = b - a;
    let more = if passes.v() >= 0.0 {
        carried_on([a, b], along, part, [low, high])
    } else {
        carried_on([b, a], along, -part + 1.0, [low, high])
    };
    let beside = passes * within(more, across) - wide * within(aside, across);
    let enters_a = if seen_a.v() < 0.0 { -seen_a } else { none };
    let enters_b = if seen_b.v() > 0.0 { seen_b } else { none };
    [
        beside - (wide + enters_a) * across,
        (wide + enters_b) * across - beside,
    ]
}

/// Out of the cell by spreading through a piece, W; the temperature on it; and the heat that
/// enters, W. `enters`: fluid does, so warm.
fn of_piece<R: Real>(n: [R; PIECE], edge: Edge, enters: Option<f64>) -> [R; 3] {
    let [t, shifted, lets, size, low, high] = n;
    match edge {
        Edge::Value(outside) => {
            let near = t + within(shifted, -t + outside);
            let heat = lets * size * (-near + outside);
            [-heat, R::of(outside), heat]
        }
        Edge::Film(film, outside) => {
            let near = t + within(shifted, -t + outside);
            let both = lets * film / (lets + film);
            let heat = both * size * (-near + outside);
            [-heat, (lets * near + film * outside) / (lets + film), heat]
        }
        Edge::Enters(q) => {
            let near = Real::max(Real::min(t + shifted, high), low);
            let at = match enters {
                Some(brings) => R::of(brings),
                None if lets.v() > 0.0 => near + R::of(q) / lets,
                None => near,
            };
            [size * -q, at, size * q]
        }
        // Heat through bodies is refused before.
        Edge::Joined(_) => [R::of(0.0), t, R::of(0.0)],
    }
}

/// How well a piece lets heat pass, W/(m K), with its slopes with speed and distance.
fn spreads(fluid: &Fluid, speed: f64, apart: f64, viscosity: [f64; 3]) -> [f64; 3] {
    let own = fluid.conductivity;
    let star = (viscosity[0] * speed / (apart * fluid.density))
        .max(0.0)
        .sqrt();
    let y = fluid.density * star * apart / fluid.viscosity;
    if y.is_nan() || y <= 1e-6 {
        return [own, 0.0, 0.0];
    }
    let prandtl = fluid.prandtl();
    let gives = |y: f64| (prandtl * y / temperature_law(y, prandtl)).max(1.0);
    let e = 1e-5 * y;
    let steep = own * (gives(y + e) - gives(y - e)) / (2.0 * e);
    // The friction is the viscosity there times the speed over the distance.
    let by_speed = 0.5 * y * (viscosity[1] / viscosity[0] + 1.0 / speed);
    let by_apart = 0.5 * y * (viscosity[2] / viscosity[0] + 1.0 / apart);
    [own * gives(y), steep * by_speed, steep * by_apart]
}

impl Warmth {
    /// `t` and `at`: as the flow settled, `made`: W in each cell.
    pub fn new(
        of: &Settled,
        fluid: &Fluid,
        (t, at): (Vec<f64>, Vec<f64>),
        edges: Vec<Edge>,
        brings: Vec<f64>,
        made: Vec<f64>,
    ) -> Warmth {
        let cells = of.cells;
        let known = (edges.iter())
            .map(|e| !matches!(e, Edge::Enters(_)))
            .collect();
        let gradient = Gradient::new(cells, known);
        let spread_at = (cells.outer())
            .map(|(i, _, s)| {
                let rub = of.eddies.as_ref().and_then(|e| e.rubs[i].as_ref());
                rub.map_or([fluid.conductivity, 0.0, 0.0], |r| {
                    spreads(fluid, r.speed, s.apart, r.law.viscosity)
                })
            })
            .collect();
        let mut out = Warmth {
            grad: gradient.of(cells, &t, &at),
            around: Vec::new(),
            pattern: Pattern::new(cells.count(), cells.faces.iter().map(|f| (f.from, f.to))),
            capacity: fluid.heat_capacity,
            conducts: fluid.conductivity,
            t,
            at,
            gradient,
            edges,
            brings,
            spread_at,
            made,
        };
        out.around = out.look_around(of);
        out
    }

    /// `scheme::room` with the places.
    fn look_around(&self, of: &Settled) -> Vec<[(f64, Near); 2]> {
        let own = |(i, v): (usize, &f64)| [(*v, Near::Cell(i as u32)); 2];
        let mut out: Vec<_> = self.t.iter().enumerate().map(own).collect();
        let mut meets = |c: usize, v: f64, near: Near| {
            if v < out[c][0].0 {
                out[c][0] = (v, near);
            }
            if v > out[c][1].0 {
                out[c][1] = (v, near);
            }
        };
        for f in &of.cells.faces {
            meets(f.from as usize, self.t[f.to as usize], Near::Cell(f.to));
            meets(f.to as usize, self.t[f.from as usize], Near::Cell(f.from));
        }
        for (i, b) in of.cells.bounds.iter().enumerate() {
            if of.passes_in(i) > 0.0 || !matches!(self.edges[i], Edge::Enters(_)) {
                meets(b.cell as usize, self.at[i], Near::Bound(i as u32));
            }
        }
        out
    }

    /// The numbers of a face, and the cell the flow comes from.
    fn face<R: Real>(
        &self,
        of: &Settled,
        i: usize,
        put: impl Fn(f64, usize) -> R,
    ) -> ([R; FACE], usize) {
        let (f, s) = (&of.cells.faces[i], &of.cells.face[i]);
        let (a, b) = (f.from as usize, f.to as usize);
        let seen = of.seen(i).map(|v| v * self.capacity);
        let up = self.comes_from(of, i);
        let along = match up == a {
            true => self.grad[a].dot(f.step()),
            false => -self.grad[b].dot(f.step()),
        };
        let aside = self.grad[b].dot(s.shift_to) - self.grad[a].dot(s.shift_from);
        let [low, high] = self.around[up].map(|w| w.0);
        let wide = self.spread(of, i) * s.size / s.apart;
        let all = [
            self.t[a], self.t[b], aside, along, low, high, seen[0], seen[1], wide, s.second,
        ];
        let mut k = 0;
        let numbers = all.map(|v| {
            k += 1;
            put(v, k - 1)
        });
        (numbers, up)
    }

    /// The cell upstream of a face, as `Transport::passes` tells it.
    pub fn comes_from(&self, of: &Settled, face: usize) -> usize {
        let f = &of.cells.faces[face];
        let [a, b] = of.seen(face);
        match a * b <= 0.0 || a >= 0.0 {
            true => f.from as usize,
            false => f.to as usize,
        }
    }

    /// W/(m K) at a face between cells.
    fn spread(&self, of: &Settled, face: usize) -> f64 {
        let (f, s) = (&of.cells.faces[face], &of.cells.face[face]);
        let eddies = of.eddies.as_ref().map_or(0.0, |e| {
            s.mean(e.added(f.from as usize), e.added(f.to as usize))
        });
        self.conducts + self.by_eddies() * eddies
    }

    /// What a Pa s of the eddies adds to it.
    pub fn by_eddies(&self) -> f64 {
        self.capacity / TURBULENT_PRANDTL
    }

    fn piece<R: Real>(&self, of: &Settled, i: usize, put: impl Fn(f64, usize) -> R) -> [R; 3] {
        let (c, s) = (of.cells.bounds[i].cell as usize, &of.cells.bound[i]);
        let [low, high] = self.around[c].map(|w| w.0);
        let all = [
            self.t[c],
            self.grad[c].dot(s.shift),
            self.spread_at[i][0] / s.apart,
            s.size,
            low,
            high,
        ];
        let mut k = 0;
        let numbers = all.map(|v| {
            k += 1;
            put(v, k - 1)
        });
        let enters = (of.passes_in(i) > 0.0).then_some(self.brings[i]);
        of_piece(numbers, self.edges[i], enters)
    }

    /// The temperature on a piece, and the heat that enters by it, W.
    pub fn told(&self, of: &Settled, piece: usize) -> [f64; 2] {
        let [_, at, heat] = self.piece(of, piece, |v, _| v);
        [at, heat]
    }

    /// The balances as they stand, by cell, W; zero once the heat has settled.
    pub fn left(&self, of: &Settled) -> Vec<f64> {
        let cells = of.cells;
        let mut left: Vec<f64> = self.made.iter().map(|m| -m).collect();
        for (i, a, b, _) in cells.inner() {
            let [ra, rb] = of_face(self.face(of, i, |v, _| v).0);
            left[a] += ra;
            left[b] += rb;
        }
        for (i, c, _) in cells.outer() {
            let [out, ..] = self.piece(of, i, |v, _| v);
            let enters = of.passes_in(i) * self.capacity;
            left[c] += out + enters * (self.t[c] - self.brings[i]);
        }
        left
    }

    /// What does not balance, over the heat at work.
    pub fn off(&self, of: &Settled) -> f64 {
        let (mut walls, mut carried) = (0.0, 0.0);
        for i in 0..of.cells.bounds.len() {
            walls += self.told(of, i)[1].abs();
            carried += of.passes_in(i) * self.capacity;
        }
        let (low, high) = (self.t.iter().chain(&self.at))
            .fold((f64::MAX, f64::MIN), |(l, h), v| (l.min(*v), h.max(*v)));
        let made: f64 = self.made.iter().map(|m| m.abs()).sum();
        let work = (0.5 * walls + made).max(1e-4 * carried * (high - low));
        self.left(of).iter().map(|v| v.abs()).sum::<f64>() / work.max(f64::MIN_POSITIVE)
    }

    pub fn balances(&self, of: &Settled) -> bool {
        self.off(of) < CALM
    }

    /// How the balances weighted by `z`, and the result behind `seeds`, change with each
    /// temperature and with what lies between.
    pub fn back(&self, of: &Settled, z: &[f64], seeds: Option<&WarmSeeds>) -> WarmBack {
        let cells = of.cells;
        let n = cells.count();
        let mut out = WarmBack {
            t: vec![0.0; n],
            grad: vec![DVec3::ZERO; n],
            faces: Vec::with_capacity(cells.faces.len()),
            pieces: vec![[0.0; 3]; cells.bounds.len()],
        };
        // With the gradients, and with the temperatures on the boundary.
        let mut grad = vec![DVec3::ZERO; n];
        let mut at = vec![0.0; cells.bounds.len()];
        let put = |near: Near, by: f64, t: &mut [f64], at: &mut [f64]| match near {
            Near::Cell(c) => t[c as usize] += by,
            Near::Bound(b) => at[b as usize] += by,
        };
        for (i, a, b, s) in cells.inner() {
            let (numbers, up) = self.face(of, i, Dual::<FACE>::input);
            let [ra, rb] = of_face(numbers);
            let d: [f64; FACE] = std::array::from_fn(|k| z[a] * ra.d[k] + z[b] * rb.d[k]);
            out.t[a] += d[0];
            out.t[b] += d[1];
            grad[b] += s.shift_to * d[2];
            grad[a] -= s.shift_from * d[2];
            let step = cells.faces[i].step();
            grad[up] += step * if up == a { d[3] } else { -d[3] };
            for (side, by) in [d[4], d[5]].into_iter().enumerate() {
                put(self.around[up][side].1, by, &mut out.t, &mut at);
            }
            out.faces.push([d[2], d[3], d[6], d[7], d[8], d[9]]);
        }
        // Each piece with a weight on what leaves by it, its temperature and its heat.
        let piece =
            |i: usize, by: [f64; 3], out: &mut WarmBack, grad: &mut [DVec3], at: &mut [f64]| {
                let c = cells.bounds[i].cell as usize;
                let own = self.piece(of, i, Dual::<PIECE>::input);
                let d: [f64; PIECE] =
                    std::array::from_fn(|k| (own.iter().zip(by)).map(|(o, by)| o.d[k] * by).sum());
                out.t[c] += d[0];
                grad[c] += cells.bound[i].shift * d[1];
                for (own, more) in out.pieces[i].iter_mut().zip(&d[1..4]) {
                    *own += more;
                }
                for (side, by) in [d[4], d[5]].into_iter().enumerate() {
                    put(self.around[c][side].1, by, &mut out.t, at);
                }
            };
        for (i, c, _) in cells.outer() {
            let by = seeds.map_or([0.0; 2], |s| [s.at[i], s.heat[i]]);
            piece(i, [z[c], by[0], by[1]], &mut out, &mut grad, &mut at);
            out.t[c] += z[c] * of.passes_in(i) * self.capacity;
        }
        let mut first = 0.0;
        for turn in 0..TURNS {
            (self.gradient).back(cells, &grad, &mut out.t, &mut at);
            out.grad.iter_mut().zip(&grad).for_each(|(a, b)| *a += *b);
            grad.fill(DVec3::ZERO);
            // Only behind a film the temperature of the boundary is not given.
            let films = |i: &usize| matches!(self.edges[*i], Edge::Film(..));
            let now = std::mem::replace(&mut at, vec![0.0; cells.bounds.len()]);
            let size: f64 = (0..now.len()).filter(films).map(|i| now[i].abs()).sum();
            if turn == 0 {
                first = size;
            }
            if size <= 1e-12 * first {
                break;
            }
            for i in (0..now.len()).filter(films) {
                piece(i, [0.0, now[i], 0.0], &mut out, &mut grad, &mut at);
            }
        }
        out
    }

    /// The simple balances of first order, transposed.
    fn simple(&self, of: &Settled) -> Matrix {
        let cells = of.cells;
        let mut m = Matrix::zero(&self.pattern);
        for (i, a, b, s) in cells.inner() {
            let wide = self.spread(of, i) * s.size / s.apart;
            let seen = of.seen(i).map(|v| v * self.capacity);
            let feels = [wide + (-seen[0]).max(0.0), wide + seen[1].max(0.0)];
            let [ab, ba] = self.pattern.pairs[i];
            m.values[ba as usize] -= feels[0];
            m.values[ab as usize] -= feels[1];
            m.add_diag(a, feels[0]);
            m.add_diag(b, feels[1]);
        }
        for (i, c, _) in cells.outer() {
            let own = self.piece(of, i, Dual::<PIECE>::input);
            let held = own[0].d[0].max(0.0);
            m.add_diag(c, held + of.passes_in(i) * self.capacity);
        }
        m
    }

    /// The weights of the balances under which the result does not change with any
    /// temperature, and what is left over the start.
    pub fn weights(
        &self,
        of: &Settled,
        seeds: &WarmSeeds,
        watch: &mut Watch,
    ) -> Result<(Vec<f64>, f64), FlowError> {
        let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
        let add = |a: &mut [f64], f: f64, b: &[f64]| {
            a.iter_mut().zip(b).for_each(|(a, b)| *a += f * b);
        };
        let mut out = vec![0.0; of.cells.count()];
        let mut left: Vec<f64> = (self.back(of, &out, Some(seeds)).t.iter())
            .map(|v| -v)
            .collect();
        let first = dot(&left, &left).sqrt();
        if first == 0.0 {
            return Ok((out, 0.0));
        }
        let grid = Multigrid::new(self.simple(of));
        let goal = Goal {
            part: 0.05,
            rounds: 12,
        };
        let mut kept: Vec<(Vec<f64>, Vec<f64>)> = Vec::new();
        let mut size = first;
        for _ in 0..ROUNDS {
            if (watch.stopped)() {
                return Err(FlowError::Stopped);
            }
            let mut step = vec![0.0; left.len()];
            gcr(&grid, &left, &mut step, goal);
            let mut made = self.back(of, &step, None).t;
            for (s, m) in &kept {
                let f = dot(&made, m);
                add(&mut step, -f, s);
                add(&mut made, -f, m);
            }
            let long = dot(&made, &made).sqrt();
            if !(long.is_finite() && long > 0.0) {
                break;
            }
            step.iter_mut().for_each(|v| *v /= long);
            made.iter_mut().for_each(|v| *v /= long);
            let f = dot(&left, &made);
            add(&mut out, f, &step);
            add(&mut left, -f, &made);
            size = dot(&left, &left).sqrt();
            if size <= ENOUGH * first {
                break;
            }
            if kept.len() == KEPT {
                kept.clear();
            }
            kept.push((step, made));
        }
        Ok((out, size / first))
    }

    /// What the weights say of the flow that carries the heat goes on into `seeds`.
    pub fn into_flow(&self, of: &Settled, z: &[f64], back: &WarmBack, seeds: &mut Seeds) {
        let cells: &Cells = of.cells;
        seeds.flux = (back.faces.iter())
            .map(|d| self.capacity * (d[2] + d[3]))
            .collect();
        for (i, c, _) in cells.outer() {
            if of.passes_in(i) > 0.0 {
                seeds.q[i] -= self.capacity * z[c] * (self.t[c] - self.brings[i]);
            }
        }
        if of.eddies.is_none() {
            return;
        }
        seeds.added = vec![0.0; cells.count()];
        for (i, a, b, s) in cells.inner() {
            let by = back.faces[i][4] * self.by_eddies() * s.size / s.apart;
            seeds.added[a] += by * (1.0 - s.second);
            seeds.added[b] += by * s.second;
        }
        seeds.past = (cells.outer())
            .map(|(i, _, s)| back.pieces[i][1] * self.spread_at[i][1] / s.apart)
            .collect();
    }
}

#[cfg(test)]
#[path = "../adjoint_warm_tests.rs"]
mod tests;
