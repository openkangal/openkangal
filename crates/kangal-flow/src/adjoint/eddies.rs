// SPDX-License-Identifier: AGPL-3.0-or-later
//! The two equations of the turbulence in a settled flow, gone through backwards: how their
//! weighted balances change with `k` and `omega`, with the flow and with the walls
//! (docs/design/adjoint-flow.md, "Turbulence").
//!
//! The balances are those of `turbulence/two.rs` and `scheme/carry.rs` when nothing changes any
//! more. In cells at walls, and where a value has sunk to its least, the value is given
//! and that is its balance. The weights of a change of `k` or `omega` are told for changes as
//! parts of the value: its size differs a millionfold between a wall and the stream.

use super::back::outer;
use super::settled::Settled;
use crate::fluid::rate;
use crate::parallel;
use crate::scheme::{Cells, FaceShape, Gradient};
use crate::solve::{Edges, Meets};
use crate::turbulence::{past_wall, turning, Followed, Local, OfPiece};
use crate::{Axis, Entering};
use glam::{DMat3, DVec3};

/// `k` and `omega` are not let below this.
const LEAST: [f64; 2] = [1e-14, 1e-10];
/// See `turbulence::brought`.
const LEAST_BROUGHT: f64 = 1e-12;
const WORK: usize = 4000;
/// `k` times `omega` times this dies away.
const DIES: f64 = 0.09;

/// A piece of a wall with friction.
pub(super) struct Rub {
    pub speed: f64,
    /// All of the velocity past it, as `past_wall`.
    pub past: DVec3,
    /// The way the fluid passes.
    pub along: DVec3,
    pub law: OfPiece,
    /// Its part of the wall its cell touches, m² in the sum.
    pub whole: f64,
}

pub(super) struct Eddies {
    pub values: [Vec<f64>; 2],
    /// The gradients of both, as the rows x and y.
    pub rise: Vec<DMat3>,
    pub gradient: Gradient,
    pub local: Vec<Local>,
    pub rubs: Vec<Option<Rub>>,
    /// Of cells at walls: `omega` and the energy made.
    pub at_wall: Vec<Option<[f64; 2]>>,
    /// Cells whose value is given.
    pub held: [Vec<bool>; 2],
    /// Of what flows in at each piece, for the velocity there.
    pub brings: Vec<[f64; 2]>,
    entering: Vec<Entering>,
    /// To the nearest wall, and the piece of it.
    pub away: Vec<(f64, u32)>,
    density: f64,
    nu: f64,
}

/// How the sum changes with what lies between the unknowns and the balances of the turbulence.
pub(super) struct Stir {
    /// With the flow through each face, and out through each piece, kg/s.
    pub flux: Vec<f64>,
    pub q: Vec<f64>,
    /// With the velocity at each piece where something flows in.
    pub u_at: Vec<DVec3>,
    /// With `k` and `omega`, and with the spreading of both, by cell.
    pub value: [Vec<f64>; 2],
    pub spread: [Vec<f64>; 2],
    /// With their gradients, as `Eddies::rise`.
    pub rise: Vec<DMat3>,
    /// With the added viscosity in the cells, and with the whole one at walls.
    pub added: Vec<f64>,
    pub at_walls: Vec<f64>,
    /// With the distance to the wall, by cell.
    pub away: Vec<f64>,
    /// With `omega` and the energy made that a wall gives its cell.
    pub from_wall: Vec<[f64; 2]>,
}

/// How a value passes a face: the difference across it, with what centres beside the face
/// add, and how that part changes with the difference (0: it does not) or, inside its
/// limits, with the gradients.
pub(super) struct Across {
    pub straight: f64,
    pub aside: f64,
    pub limited: Option<f64>,
}

impl Across {
    pub fn new(straight: f64, aside: f64) -> Across {
        match aside.abs() > straight.abs() {
            true => {
                let turns = aside.signum() * if straight < 0.0 { -1.0 } else { 1.0 };
                Across {
                    straight,
                    aside: turns * straight,
                    limited: Some(turns),
                }
            }
            false => Across {
                straight,
                aside,
                limited: None,
            },
        }
    }
}

/// A row of a matrix of gradients.
pub(super) fn row(m: &DMat3, which: usize) -> DVec3 {
    m.row(which)
}

impl Eddies {
    pub fn new(
        of: Followed,
        cells: &Cells,
        edges: &Edges,
        (u, u_at): (&[DVec3], &[DVec3]),
        turn: &[DMat3],
        frames: &[Option<Axis>],
        (density, viscosity): (f64, f64),
    ) -> Eddies {
        let n = cells.count();
        let nu = viscosity / density;
        let gradient = Gradient::new(cells, vec![false; cells.bounds.len()]);
        let both: Vec<DVec3> = (of.values[0].iter().zip(&of.values[1]))
            .map(|(k, o)| DVec3::new(*k, *o, 0.0))
            .collect();
        let rise = gradient.of_vector(cells, &both, &vec![DVec3::ZERO; cells.bounds.len()]);

        let mut wholes = vec![0.0; n];
        for (i, c, s) in cells.outer() {
            if edges.meets[i].is_wall() {
                wholes[c] += s.size;
            }
        }
        let mut at_wall: Vec<Option<[f64; 2]>> = vec![None; n];
        let mut rubs = Vec::with_capacity(cells.bounds.len());
        for (i, c, s) in cells.outer() {
            let Meets::Wall(v) = edges.meets[i] else {
                rubs.push(None);
                continue;
            };
            let frame = frames.get(c).copied().flatten();
            let past = past_wall(u[c], v, frame, cells.bounds[i].offset);
            let slides = past - s.unit * past.dot(s.unit);
            let speed = slides.length();
            let law = of.piece(i, (speed, s.apart), (density, nu));
            let part = s.size / wholes[c];
            let own = at_wall[c].get_or_insert([0.0; 2]);
            own[0] += law.omega[0] * part;
            own[1] += law.makes[0] * part;
            rubs.push(Some(Rub {
                speed,
                past,
                along: slides.normalize_or_zero(),
                law,
                whole: wholes[c],
            }));
        }
        let local = parallel::collect(n, WORK, |i| {
            let slopes = row(&rise[i], 0).dot(row(&rise[i], 1));
            let at = [
                of.values[0][i],
                of.values[1][i],
                rate(&turn[i]),
                turning(&turn[i]),
                slopes,
                of.away[i].0,
                at_wall[i].map_or(0.0, |w| w[1]),
            ];
            of.cell(at, at_wall[i].is_some(), (density, nu))
        });
        let low = |w: usize| of.values[w].iter().map(move |v| *v <= LEAST[w]);
        let held = [
            low(0).collect(),
            low(1)
                .zip(&at_wall)
                .map(|(l, w)| l || w.is_some())
                .collect(),
        ];
        let entering = edges.entering.clone();
        let brings = (entering.iter().zip(u_at))
            .map(|(e, u)| {
                crate::turbulence::brought(nu, e.turbulence * u.length(), e.viscosity_ratio)
            })
            .collect();
        Eddies {
            values: of.values,
            rise,
            gradient,
            local,
            rubs,
            at_wall,
            held,
            brings,
            entering,
            away: of.away,
            density,
            nu,
        }
    }

    /// The added viscosity in a cell, Pa s.
    pub fn added(&self, cell: usize) -> f64 {
        self.local[cell].value[2]
    }

    /// What spreads a value in a cell, Pa s.
    pub fn spread(&self, which: usize, cell: usize) -> f64 {
        self.density * self.nu + self.local[cell].value[3 + which]
    }

    /// What holds the balance of a value on its diagonal in a cell, 1/s times the density: what
    /// dies away of it, or the whole slope where that is more.
    pub fn dies(&self, which: usize, cell: usize) -> f64 {
        let own = self.density * DIES * self.values[1][cell];
        own.max(self.local[cell].by[which][which])
    }

    /// The weight of the balance of a value; none where the value is given.
    pub fn weight(&self, by: &[Vec<f64>; 2], which: usize, cell: usize) -> f64 {
        match self.held[which][cell] {
            true => 0.0,
            false => by[which][cell],
        }
    }

    /// How a value passes a face.
    pub fn across(&self, which: usize, (a, b): (usize, usize), s: &FaceShape) -> Across {
        let v = &self.values[which];
        let aside =
            row(&self.rise[b], which).dot(s.shift_to) - row(&self.rise[a], which).dot(s.shift_from);
        Across::new(v[b] - v[a], aside)
    }

    /// How what flows in changes with the velocity it has.
    fn brings_by(&self, bound: usize, u: DVec3) -> [DVec3; 2] {
        let e = &self.entering[bound];
        if self.brings[bound][0] <= LEAST_BROUGHT {
            return [DVec3::ZERO; 2];
        }
        let k = u * (3.0 * e.turbulence * e.turbulence);
        [k, k / (self.nu * e.viscosity_ratio.max(1e-3))]
    }

    /// What the balances weighted by `by` change with on the way from cell to cell.
    pub fn carry(&self, by: &[Vec<f64>; 2], of: &Settled) -> Stir {
        let cells = of.cells;
        let (n, m) = (cells.count(), cells.bounds.len());
        let none = || [vec![0.0; n], vec![0.0; n]];
        let mut out = Stir {
            flux: vec![0.0; cells.faces.len()],
            q: vec![0.0; m],
            u_at: vec![DVec3::ZERO; m],
            value: none(),
            spread: none(),
            rise: vec![DMat3::ZERO; n],
            added: vec![0.0; n],
            at_walls: vec![0.0; m],
            away: vec![0.0; n],
            from_wall: vec![[0.0; 2]; n],
        };
        for which in 0..2 {
            let axis = [DVec3::X, DVec3::Y][which];
            for (i, a, b, s) in cells.inner() {
                let (za, zb) = (self.weight(by, which, a), self.weight(by, which, b));
                if za == 0.0 && zb == 0.0 {
                    continue;
                }
                let [seen_a, seen_b] = of.seen(i);
                let passes = self.across(which, (a, b), s);
                let wide = s.size / s.apart;
                let spreads = s.mean(self.spread(which, a), self.spread(which, b)) * wide;
                let more = zb - za;
                let mut with = more * spreads;
                match passes.limited {
                    Some(turns) => with *= 1.0 + turns,
                    None => {
                        out.rise[b] += outer(axis * (more * spreads), s.shift_to);
                        out.rise[a] -= outer(axis * (more * spreads), s.shift_from);
                    }
                }
                // What enters a cell from upstream.
                if seen_b > 0.0 {
                    with += zb * seen_b;
                    out.flux[i] += zb * passes.straight;
                }
                if seen_a < 0.0 {
                    with += za * seen_a;
                    out.flux[i] += za * passes.straight;
                }
                out.value[which][b] += with;
                out.value[which][a] -= with;
                let spread = more * wide * (passes.straight + passes.aside);
                out.spread[which][a] += spread * (1.0 - s.second);
                out.spread[which][b] += spread * s.second;
            }
            for (i, c, _) in cells.outer() {
                let enters = of.passes_in(i);
                let z = self.weight(by, which, c);
                if enters == 0.0 || z == 0.0 {
                    continue;
                }
                out.value[which][c] += z * enters;
                out.q[i] -= z * (self.values[which][c] - self.brings[i][which]);
                out.u_at[i] -= self.brings_by(i, of.state.u_at[i])[which] * (z * enters);
            }
        }
        out
    }

    /// The rest: what each cell makes of it, once all that hangs on its viscosity is in `out`.
    /// Adds what changes with the gradient of the velocity to `turns` and with the velocity to
    /// `u`; gives what changes with `k` and `omega`, as parts of them.
    pub fn close(
        &self,
        by: &[Vec<f64>; 2],
        of: &Settled,
        out: &mut Stir,
        (turns, u): (&mut [DMat3], &mut [DVec3]),
    ) -> [Vec<f64>; 2] {
        let cells = of.cells;
        for i in 0..cells.count() {
            let volume = cells.volume[i];
            let weights = [
                self.weight(by, 0, i) * volume,
                self.weight(by, 1, i) * volume,
                out.added[i],
                out.spread[0][i],
                out.spread[1][i],
            ];
            let with = |input: usize| -> f64 {
                let each = weights.iter().zip(&self.local[i].by);
                each.map(|(w, by)| w * by[input]).sum()
            };
            out.value[0][i] += with(0);
            out.value[1][i] += with(1);
            for which in 0..2 {
                if self.held[which][i] {
                    out.value[which][i] += by[which][i];
                }
            }
            let turn = &of.turn[i];
            for (input, size, even) in [(2, rate(turn), 1.0), (3, turning(turn), -1.0)] {
                if size > 0.0 {
                    turns[i] += (*turn + turn.transpose() * even) * (with(input) / size);
                }
            }
            let (k, omega) = (row(&self.rise[i], 0), row(&self.rise[i], 1));
            out.rise[i] += (outer(DVec3::X, omega) + outer(DVec3::Y, k)) * with(4);
            out.away[i] = with(5);
            if self.at_wall[i].is_some() {
                out.from_wall[i] = [-by[1][i], with(6)];
            }
        }
        for (i, c, s) in cells.outer() {
            if let Some(rub) = &self.rubs[i] {
                u[c] += rub.along * self.by_speed(rub, out, i, c, s.size, 1);
            }
        }
        let mut both = vec![DVec3::ZERO; cells.count()];
        let mut at = vec![DVec3::ZERO; cells.bounds.len()];
        self.gradient
            .back_vector(cells, &out.rise, &mut both, &mut at);
        [0, 1].map(|w| {
            let own = out.value[w].iter().zip(&both).zip(&self.values[w]);
            own.map(|((own, more), v)| (own + more[w]) * v).collect()
        })
    }

    /// How the sum changes with the speed past a piece of a wall (1), or its distance (2).
    pub fn by_speed(
        &self,
        rub: &Rub,
        out: &Stir,
        bound: usize,
        cell: usize,
        size: f64,
        which: usize,
    ) -> f64 {
        let [omega, makes] = out.from_wall[cell].map(|w| w * size / rub.whole);
        out.at_walls[bound] * rub.law.viscosity[which]
            + omega * rub.law.omega[which]
            + makes * rub.law.makes[which]
    }

    /// The balances as they stand, by cell; zero in a flow that has settled. For tests, and
    /// as a check of the flow the weights are asked for.
    pub fn left(&self, of: &Settled) -> [Vec<f64>; 2] {
        let cells = of.cells;
        [0, 1].map(|which| {
            let v = &self.values[which];
            let mut out: Vec<f64> = (0..cells.count())
                .map(|i| self.local[i].value[which] * cells.volume[i])
                .collect();
            for (i, a, b, s) in cells.inner() {
                let [seen_a, seen_b] = of.seen(i);
                let passes = self.across(which, (a, b), s);
                let spreads = s.mean(self.spread(which, a), self.spread(which, b));
                let spread = spreads * s.size / s.apart * (passes.straight + passes.aside);
                out[a] -= spread + (-seen_a).max(0.0) * passes.straight;
                out[b] += spread + seen_b.max(0.0) * passes.straight;
            }
            for (i, c, _) in cells.outer() {
                let enters = of.passes_in(i);
                out[c] += enters * (v[c] - self.brings[i][which]);
            }
            for (i, out) in out.iter_mut().enumerate() {
                if self.held[which][i] {
                    *out = match (which, self.at_wall[i]) {
                        (1, Some(wall)) => v[i] - wall[0],
                        _ => v[i] - LEAST[which],
                    };
                }
            }
            out
        })
    }

    /// The part of the balances the turbulence is off by: what is left over what dies away.
    pub fn off(&self, of: &Settled) -> f64 {
        let left = self.left(of);
        let part = |which: usize| {
            let dies = |i: usize| match self.held[which][i] {
                true => 0.0,
                false => {
                    let own = self.values[which][i] * self.values[1][i];
                    own * self.density * DIES * of.cells.volume[i]
                }
            };
            let all: f64 = (0..left[which].len()).map(dies).sum();
            let free = left[which].iter().zip(&self.held[which]);
            let off: f64 = free.filter(|f| !*f.1).map(|f| f.0.abs()).sum();
            off / all.max(f64::MIN_POSITIVE)
        };
        part(0).max(part(1))
    }
}
