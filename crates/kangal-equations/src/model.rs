// SPDX-License-Identifier: AGPL-3.0-or-later
//! A model as numbers: its states, their slopes, what is seen of it, and the
//! way back onto the equations that had to be differentiated.
//!
//! Between events truths stay as they are. The simple way is taken for what
//! was differentiated: all states go on, and after each step they are put back
//! by the least change that makes those equations true again.

mod begin;
mod events;

use crate::expr::{Look, E};
use crate::flat::{flatten, Changes, Flat};
use crate::order::{sort, Block, Sorted};
use crate::solve::{eliminate, least_change};
use crate::tree::{ports, Class};
use crate::EquationError;
use std::rc::Rc;

/// Rounds for one block of equations, and halvings of one of them.
const ROUNDS: usize = 60;
const HALVINGS: usize = 30;

/// Where a model stands.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Seat {
    pub t: f64,
    pub inputs: Vec<f64>,
    pub states: Vec<f64>,
    /// What changes only at events, with what the model remembers of them.
    pub kept: Vec<f64>,
    /// All unknowns; those that are not states are the first guess for the
    /// next time.
    pub values: Vec<f64>,
}

#[derive(Debug)]
pub struct Model {
    flat: Flat,
    sorted: Sorted,
    /// Inputs and outputs in the order they are written.
    inputs: Vec<usize>,
    input_names: Vec<String>,
    watched: Vec<E>,
}

impl Model {
    /// The last of `classes`. What is watched begins with its outputs.
    pub fn new(classes: &[Rc<Class>], changes: &Changes) -> Result<Model, EquationError> {
        let mut flat = flatten(classes, changes)?;
        let equations = std::mem::take(&mut flat.equations);
        let sorted = sort(equations, &mut flat.unknowns)?;
        let [input_names, outputs] = ports(classes);
        let place = |n: &String| {
            flat.unknowns
                .iter()
                .position(|u| u.is_input && u.name == *n)
        };
        let inputs: Option<Vec<usize>> = input_names.iter().map(place).collect();
        let count = flat.unknowns.iter().filter(|u| u.is_input).count();
        let inputs = inputs.filter(|i| i.len() == count);
        let Some(inputs) = inputs else {
            return EquationError::model("each input of the model is one number or truth");
        };
        let mut out = Model {
            flat,
            sorted,
            inputs,
            input_names,
            watched: Vec::new(),
        };
        for name in &outputs {
            out.watch(name)?;
        }
        Ok(out)
    }

    pub fn inputs(&self) -> &[String] {
        &self.input_names
    }

    /// The names of the states.
    pub fn states(&self) -> impl Iterator<Item = &str> + '_ {
        let all = self.sorted.states.iter();
        all.map(|s| self.flat.unknowns[*s].name.as_str())
    }

    /// How often each equation had to be differentiated, as they stand in the
    /// text.
    pub fn differentiated(&self) -> Vec<usize> {
        let rows = &self.sorted.rows;
        let first = rows.iter().filter(|r| r.times == 0);
        let last = first.map(|r| {
            let mut own = r;
            while let Some(next) = own.next {
                own = &rows[next];
            }
            own.times
        });
        last.collect()
    }

    /// Also shows the number `name`; its place among what is shown.
    pub fn watch(&mut self, name: &str) -> Result<usize, EquationError> {
        let own = self.flat.names.get(name.trim());
        let Some(own) = own else {
            return EquationError::model(format!("there is no {name} in the model"));
        };
        self.watched.push(own.clone());
        Ok(self.watched.len() - 1)
    }

    /// What is watched, at `seat`, whose values are up to date.
    pub fn shown(&self, seat: &Seat) -> Vec<f64> {
        let l = self.look(seat, Some(self.stand(&seat.kept)));
        self.watched.iter().map(|e| l.at(e)).collect()
    }

    fn look<'a>(&'a self, seat: &'a Seat, stand: Option<&'a [f64]>) -> Look<'a> {
        let kept = &seat.kept[..self.flat.kept.len()];
        Look {
            time: seat.t,
            values: &seat.values,
            kept,
            before: kept,
            relations: &self.flat.relations,
            stand,
            beats: &[],
            is_first: false,
        }
    }

    /// Brings all values up to date with states, inputs and time.
    pub fn solve(&self, seat: &mut Seat) -> Result<(), EquationError> {
        for (i, v) in self.inputs.iter().zip(&seat.inputs) {
            seat.values[*i] = *v;
        }
        for (i, v) in self.sorted.states.iter().zip(&seat.states) {
            seat.values[*i] = *v;
        }
        for b in &self.sorted.blocks {
            self.solve_block(b, seat)?;
        }
        Ok(())
    }

    fn solve_block(&self, b: &Block, seat: &mut Seat) -> Result<(), EquationError> {
        let n = b.rows.len();
        let left = |seat: &Seat| -> Vec<f64> {
            let l = self.look(seat, Some(self.stand(&seat.kept)));
            b.rows
                .iter()
                .map(|r| l.at(&self.sorted.rows[*r].e))
                .collect()
        };
        let size = |v: &[f64]| v.iter().fold(0.0, |m: f64, x| m + x.abs());
        let name = || {
            let own = b.unknowns.iter().take(5);
            let own: Vec<&str> = own.map(|u| self.flat.unknowns[*u].name.as_str()).collect();
            own.join(", ")
        };
        let mut off = left(seat);
        if !size(&off).is_finite() {
            // The guess may lie where nothing is defined.
            for u in &b.unknowns {
                seat.values[*u] = self.flat.unknowns[*u].start;
            }
            off = left(seat);
        }
        let mut before = f64::INFINITY;
        for round in 0..ROUNDS {
            if size(&off) == 0.0 {
                return Ok(());
            }
            let mut a = vec![0.0; n * n];
            {
                let l = self.look(seat, Some(self.stand(&seat.kept)));
                for (r, row) in b.rows.iter().enumerate() {
                    for (c, u) in b.unknowns.iter().enumerate() {
                        a[r * n + c] = l.slope(&self.sorted.rows[*row].e, *u).1;
                    }
                }
            }
            let mut change: Vec<f64> = off.iter().map(|v| -v).collect();
            if !eliminate(&mut a, &mut change) {
                return EquationError::unsolved(format!(
                    "nothing decides {} at {} s",
                    name(),
                    seat.t
                ));
            }
            let from: Vec<f64> = b.unknowns.iter().map(|u| seat.values[*u]).collect();
            let was = size(&off);
            let mut by = 1.0;
            for _ in 0..HALVINGS {
                for ((u, v), c) in b.unknowns.iter().zip(&from).zip(&change) {
                    seat.values[*u] = v + by * c;
                }
                off = left(seat);
                let is_better = size(&off) <= was * (1.0 - 1e-4 * by);
                // Rounding alone is left.
                let is_small = small(&from, &change, 1e-7);
                if size(&off).is_finite() && (is_better || is_small) {
                    break;
                }
                by *= 0.5;
            }
            let now = size(&change);
            let rests = round > 3 && now > 0.5 * before && small(&from, &change, 1e-7);
            if size(&off).is_finite() && (small(&from, &change, 1e-12) || rests) {
                return Ok(());
            }
            before = now;
        }
        EquationError::unsolved(format!("no value fits {} at {} s", name(), seat.t))
    }

    /// How fast the states change; the values are up to date.
    pub fn slopes(&self, seat: &Seat) -> Vec<f64> {
        let own = |s: &usize| {
            let of = self.flat.unknowns[*s].slope;
            of.map_or(0.0, |d| seat.values[d])
        };
        self.sorted.states.iter().map(own).collect()
    }

    /// Puts the states back on the equations that were differentiated, by the
    /// least change; true: something changed.
    pub fn put_back(&self, seat: &mut Seat) -> Result<bool, EquationError> {
        let own = &self.sorted.kept_to;
        if own.is_empty() {
            return Ok(false);
        }
        let weights = vec![1.0; self.sorted.states.len()];
        let mut any = false;
        for _ in 0..ROUNDS {
            for (i, v) in self.inputs.iter().zip(&seat.inputs) {
                seat.values[*i] = *v;
            }
            for (i, v) in self.sorted.states.iter().zip(&seat.states) {
                seat.values[*i] = *v;
            }
            let l = self.look(seat, Some(self.stand(&seat.kept)));
            let off: Vec<f64> = own.iter().map(|r| -l.at(&self.sorted.rows[*r].e)).collect();
            let slopes = own.iter().map(|r| {
                let e = &self.sorted.rows[*r].e;
                let states = self.sorted.states.iter();
                states.map(|s| l.slope(e, *s).1).collect()
            });
            let slopes: Vec<Vec<f64>> = slopes.collect();
            let Some(change) = least_change(&slopes, &weights, &off) else {
                break;
            };
            if small(&seat.states, &change, 1e-13) {
                return Ok(any);
            }
            let is_near = small(&seat.states, &change, 1e-9);
            for (v, c) in seat.states.iter_mut().zip(&change) {
                *v += c;
            }
            any = true;
            // The next change would be its square.
            if is_near {
                return Ok(any);
            }
        }
        EquationError::unsolved(format!(
            "at {} s the states do not fit {}",
            seat.t, self.sorted.rows[own[0]].name
        ))
    }

    /// Goes on by `h` with four stages and puts the states back; the inputs
    /// stay as they are.
    pub fn ahead(&self, seat: &mut Seat, h: f64) -> Result<(), EquationError> {
        let (from, t) = (seat.states.clone(), seat.t);
        let mut sum = vec![0.0; from.len()];
        // Where each stage looks, what it counts, and how far on the next is.
        for (at, weight, next) in [
            (0.0, 1.0, 0.5),
            (0.5, 2.0, 0.5),
            (0.5, 2.0, 1.0),
            (1.0, 1.0, 0.0),
        ] {
            seat.t = t + at * h;
            self.solve(seat)?;
            let slopes = self.slopes(seat);
            let both = sum.iter_mut().zip(&slopes);
            both.for_each(|(s, k)| *s += weight * k);
            for ((v, f), k) in seat.states.iter_mut().zip(&from).zip(&slopes) {
                *v = f + next * h * k;
            }
        }
        seat.t = t + h;
        for ((v, f), s) in seat.states.iter_mut().zip(&from).zip(&sum) {
            *v = f + h / 6.0 * s;
        }
        self.put_back(seat)?;
        self.solve(seat)
    }
}

/// Are all of `change` below this part of `of`?
fn small(of: &[f64], change: &[f64], part: f64) -> bool {
    let mut all = of.iter().zip(change);
    all.all(|(v, c)| c.abs() <= part * v.abs() + 1e-3 * part)
}
