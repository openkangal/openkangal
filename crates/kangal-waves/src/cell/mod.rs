// SPDX-License-Identifier: AGPL-3.0-or-later
//! Waves on a pattern that repeats without end, from one cell of it: what is
//! sent back, let through and taken, by each direction. Design:
//! `docs/design/waves.md`, "Patterns without end".
//!
//! * `twins.rs`: the far sides of the cell follow the near ones by a phase.
//! * `orders.rs`: the plane waves that can leave.
//! * `stuff.rs`: the even material that does the same.

mod orders;
mod stuff;
mod twins;

pub use orders::{Field, Order};
pub use stuff::{stuff, Seen, Stuff};

use crate::matrices::GONE;
use crate::model::{Medium, WallKind, WaveModel, WaveOptions};
use crate::scatter::Matrix;
use crate::vector::{J, NOTHING, ONE};
use crate::waves::{check_number, Waves};
use crate::{WaveError, Z0};
use faer::c64;
use kangal_field::edge::{triangle_functions, MOST_ON_FACE};
use kangal_field::vec3::V3;
use kangal_linsolve::{Analysis, ComplexCsr, Csr};
use orders::orders;
use twins::{outside, split, Outer, Twins};

/// What is left of the equations at most.
const LEFT: f64 = 1e-8;
/// A resonance of the cell with its ends shut is passed by this part.
const BESIDE: f64 = 1e-6;
/// How far the phase may change over a piece of a triangle, rad.
const TURN: f64 = 0.5;

/// One cell: a box whose sides across X and Y are not there; the pattern goes
/// on beyond them. mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cell {
    /// The low corner along X and Y.
    pub low: [f64; 2],
    pub sides: [f64; 2],
    /// By how much each row lies further along X than the one before, from 0
    /// to less than the first side.
    pub shift: f64,
    /// Along Z.
    pub ends: [f64; 2],
    /// Does the space go on beyond each end? At one that is shut the walls of
    /// the model stand.
    pub open: [bool; 2],
    /// How far each end is from the pattern: waves that die out on the way
    /// are left out.
    pub clear: [f64; 2],
}

/// Where a wave comes from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Comes {
    /// 0: from the low end, 1: from the high one.
    pub end: usize,
    /// rad from Z, below a quarter turn.
    pub tilt: f64,
    /// The way it runs along the pattern, rad from X.
    pub turn: f64,
}

/// One end that is open.
struct End {
    medium: Medium,
    skin: Vec<Outer>,
}

/// A cell made ready.
pub struct Pattern<'a> {
    waves: Waves<'a>,
    cell: Cell,
    twins: Twins,
    ends: [Option<End>; 2],
    entries: Csr,
    analysis: Analysis,
}

/// The answer at one wave number and angle.
#[derive(Clone, Debug)]
pub struct Passed {
    pub wave_number: f64,
    /// The waves that leave, of both ends; they stand for the rows of `s`.
    pub orders: Vec<Order>,
    /// Out of the first, into the second, as strengths of the electric field
    /// along the ends, seen at the ends.
    pub s: Matrix,
    turned: Vec<c64>,
    /// The unknowns that are left for a push of 1 of each wave.
    pushed: Vec<Vec<c64>>,
}

impl Cell {
    fn check(&self) -> Result<(), WaveError> {
        let good = |v: f64| v > 0.0 && v.is_finite();
        let bad = |what: &str| Err(WaveError::BadValue(what.into()));
        if !self.sides.into_iter().all(good) || !good(self.ends[1] - self.ends[0]) {
            return bad("the size of the cell");
        }
        if !(self.shift >= 0.0 && self.shift < self.sides[0]) {
            return bad("a shift of the rows that is not from 0 to less than the first side");
        }
        if self.open == [false; 2] {
            return bad("a cell with both ends shut");
        }
        if (0..2).any(|i| self.open[i] && !good(self.clear[i])) {
            return bad("the distance of an end from the pattern");
        }
        Ok(())
    }

    fn area(&self) -> f64 {
        self.sides[0] * self.sides[1]
    }
}

impl<'a> Pattern<'a> {
    /// The mesh must fill the box of `cell` but for bodies of metal, and
    /// nothing may be said of its outside but at the ends that are shut.
    pub fn new(
        model: &'a WaveModel<'a>,
        cell: Cell,
        options: WaveOptions<'a>,
    ) -> Result<Self, WaveError> {
        cell.check()?;
        if !model.ports.is_empty() || model.open.is_some() || model.rest != WallKind::Mirror {
            let what = "a pattern with ports, a room or walls around its cell";
            return Err(WaveError::BadValue(what.into()));
        }
        let waves = Waves::new(model, options)?;
        let outside = outside(&waves)?;
        let mut ends = [None, None];
        for (i, end) in ends.iter_mut().enumerate() {
            if cell.open[i] {
                *end = Some(End::of(&waves, &cell, i, &outside)?);
            }
        }
        let twins = Twins::new(&waves, &cell, &outside)?;
        let entries = twins.pattern(&waves);
        let analysis = Analysis::of(&entries)?;
        // Complex, and with two halves.
        if analysis.bytes().saturating_mul(4) > options.memory {
            return Err(WaveError::TooLarge);
        }
        Ok(Pattern {
            waves,
            cell,
            twins,
            ends,
            entries,
            analysis,
        })
    }

    /// The space of the cell, for fields and losses.
    pub fn waves(&self) -> &Waves<'a> {
        &self.waves
    }

    /// How many unknowns the equations have.
    pub fn unknowns(&self) -> usize {
        self.twins.count
    }

    /// The answer at the wave number `k`, 1/mm.
    pub fn at(&self, k: f64, comes: &Comes) -> Result<Passed, WaveError> {
        check_number(k)?;
        if !(comes.tilt >= 0.0 && comes.tilt < 0.4999 * std::f64::consts::PI) {
            let what = "a wave that does not come at less than 90 degrees";
            return Err(WaveError::BadValue(what.into()));
        }
        match self.solved(k, comes) {
            Err(WaveError::Solve(_)) => {
                let mut out = self.solved(k * (1.0 + BESIDE), comes)?;
                out.wave_number = k;
                Ok(out)
            }
            other => other,
        }
    }

    fn solved(&self, k: f64, comes: &Comes) -> Result<Passed, WaveError> {
        let front = self.ends.get(comes.end).and_then(|e| e.as_ref());
        let Some(front) = front else {
            let what = "a wave from an end that is shut";
            return Err(WaveError::BadValue(what.into()));
        };
        let inside = front.medium.permittivity_at(k);
        if inside.im.abs() > 1e-9 * inside.re {
            let what = "a material with a loss where the wave comes from";
            return Err(WaveError::BadValue(what.into()));
        }
        let named = [comes.turn.cos(), comes.turn.sin()];
        let along = k * (inside.re * front.medium.permeability).sqrt() * comes.tilt.sin();
        let coming = named.map(|v| along * v);
        let mut leaving = Vec::new();
        for (i, end) in self.ends.iter().enumerate() {
            if let Some(end) = end {
                leaving.extend(orders(&self.cell, i, &end.medium, k, coming, named)?);
            }
        }
        let cell = &self.cell;
        let falls = [
            coming[0] * cell.sides[0],
            coming[0] * cell.shift + coming[1] * cell.sides[1],
        ];
        let turned = self.twins.turned(falls);
        let system = &self.waves.system;
        let whole = system.values(k);
        let a = ComplexCsr {
            pattern: &self.entries,
            values: (self.twins).joined(&system.pattern, &whole, &turned, &self.entries),
        };
        let factor = (self.analysis).factor_general(&a, self.waves.options.stopped)?;
        let rows: Vec<Vec<c64>> = leaving.iter().map(|o| self.row(o, &turned)).collect();
        let mut answers = Vec::with_capacity(rows.len());
        for row in &rows {
            let side: Vec<c64> = row.iter().map(|v| v.conj()).collect();
            answers.push(factor.solve_checked(&a, &side, LEFT)?);
        }
        let n = rows.len();
        let push: Vec<c64> = leaving.iter().map(|o| J * k * o.admittance).collect();
        // What each wave has at the ends for a push of 1 at another.
        let met = Matrix::of(n, |i, j| {
            let both = rows[i].iter().zip(&answers[j]);
            both.map(|(r, x)| *r * *x).sum::<c64>() * push[j]
        });
        let one = |i: usize, j: usize| if i == j { ONE } else { NOTHING };
        let left = Matrix::of(n, |i, j| one(i, j) + met.at(i, j));
        let right = Matrix::of(n, |i, j| met.at(i, j) - one(i, j));
        let s = left.solve(&right).ok_or_else(|| {
            WaveError::Solve("the waves at the ends have no single solution".into())
        })?;
        for (x, p) in answers.iter_mut().zip(&push) {
            x.iter_mut().for_each(|x| *x *= *p);
        }
        Ok(Passed {
            wave_number: k,
            orders: leaving,
            s,
            turned,
            pushed: answers,
        })
    }

    /// The part of a wave in a field, `∫ E · E_n*` over its end, as a row over
    /// the unknowns that are left.
    fn row(&self, wave: &Order, turned: &[c64]) -> Vec<c64> {
        let mut out = vec![NOTHING; self.twins.count];
        let Some(end) = &self.ends[wave.end] else {
            return out;
        };
        let system = &self.waves.system;
        let order = system.space.order;
        let over = 1.0 / self.cell.area().sqrt();
        let number = wave.along[0].hypot(wave.along[1]);
        for t in &end.skin {
            let longest = (0..3).map(|i| {
                let (a, b) = (t.corners[i], t.corners[(i + 1) % 3]);
                (b[0] - a[0]).hypot(b[1] - a[1])
            });
            let turns = number * longest.fold(0.0, kangal_field::larger) / TURN;
            let times = turns.max(1.0).log2().ceil().min(5.0) as usize;
            let mut own = [NOTHING; MOST_ON_FACE];
            for (l, w) in split(times) {
                let f = triangle_functions(order, t.nodes, &t.flat, &l);
                let at = [0, 1].map(|k| (0..3).map(|c| l[c] * t.corners[c][k]).sum::<f64>());
                let phase = wave.along[0] * at[0] + wave.along[1] * at[1];
                let by = c64::new(0.0, phase).exp() * (w * t.flat.area * over);
                for (o, v) in own.iter_mut().zip(&f.value) {
                    *o += by * (v[0] * wave.direction[0] + v[1] * wave.direction[1]);
                }
            }
            for (id, v) in t.ids.iter().zip(own).take(order.on_face()) {
                let place = system.place[*id];
                if place != GONE {
                    self.twins.row(&mut out, place as usize, v, turned);
                }
            }
        }
        out
    }

    /// The field for these strengths of the waves that come in, each the one
    /// that leaves by the order `i` turned round: the unknowns for
    /// [`Waves::corner_fields`] and [`Waves::losses`].
    pub fn field(&self, passed: &Passed, coming: &[(usize, c64)]) -> Vec<c64> {
        let mut left = vec![NOTHING; self.twins.count];
        for (i, x) in passed.pushed.iter().enumerate() {
            // Twice what comes less what is there: `c - s c`.
            let of = |(n, c): &(usize, c64)| {
                let own = if *n == i { ONE } else { NOTHING };
                (own - passed.s.at(i, *n)) * *c
            };
            let by: c64 = coming.iter().map(of).sum();
            left.iter_mut().zip(x).for_each(|(l, x)| *l += by * *x);
        }
        self.twins.all(&left, &passed.turned)
    }
}

impl Passed {
    /// The wave of an end that goes on as the one that comes, or goes back as
    /// from a mirror.
    pub fn main(&self, end: usize, field: Field) -> Option<usize> {
        let is = |o: &Order| o.end == end && o.number == [0, 0] && o.field == field;
        self.orders.iter().position(is)
    }

    /// The part of the power that comes by wave `from` that leaves by `to`.
    pub fn share(&self, to: usize, from: usize) -> f64 {
        self.share_of(to, &[(from, ONE)])
    }

    /// The same for a mixture of waves that come.
    pub fn share_of(&self, to: usize, coming: &[(usize, c64)]) -> f64 {
        let all: f64 = (coming.iter())
            .map(|(i, c)| c.norm_sqr() * self.orders[*i].admittance.re)
            .sum();
        let out: c64 = coming.iter().map(|(i, c)| self.s.at(to, *i) * *c).sum();
        out.norm_sqr() * self.orders[to].admittance.re / all
    }

    /// The strength with which wave `i` brings `power` W onto one cell.
    pub fn strength(&self, i: usize, power: f64) -> f64 {
        (2.0 * Z0 * power / self.orders[i].admittance.re).sqrt()
    }

    /// An entry of `s` seen at the faces of the pattern: `clear` mm from the
    /// ends.
    pub fn at_faces(&self, to: usize, from: usize, clear: [f64; 2]) -> c64 {
        let way = |i: usize| self.orders[i].through * clear[self.orders[i].end];
        self.s.at(to, from) * (J * (way(to) + way(from))).exp()
    }
}

impl End {
    fn of(
        waves: &Waves,
        cell: &Cell,
        end: usize,
        outside: &[(Outer, usize)],
    ) -> Result<End, WaveError> {
        let little = 1e-6 * (cell.ends[1] - cell.ends[0]);
        let there = |p: &V3| (p[2] - cell.ends[end]).abs() < little;
        let all = outside.iter();
        let own: Vec<&(Outer, usize)> = all.filter(|(t, _)| t.corners.iter().all(there)).collect();
        let area: f64 = own.iter().map(|(t, _)| t.flat.area).sum();
        if !((area - cell.area()).abs() < 1e-5 * cell.area()) {
            let why = "something of metal reaches an open end of the cell";
            return Err(WaveError::BadMesh(why.into()));
        }
        let of = |t: usize| {
            let own = waves.surfaces.of_mesh[t] as usize;
            waves.model.medium(waves.model.mesh.region[own]).copied()
        };
        let medium = own.first().and_then(|(_, t)| of(*t));
        let same = |m: &Medium| own.iter().all(|(_, t)| of(*t) == Some(*m));
        match medium.filter(|m| m.is_even() && same(m)) {
            Some(medium) => Ok(End {
                medium,
                skin: own.into_iter().map(|(t, _)| t.clone()).collect(),
            }),
            None => {
                let what = "several materials, or one with directions, at one end of the cell";
                Err(WaveError::BadValue(what.into()))
            }
        }
    }
}
