// SPDX-License-Identifier: AGPL-3.0-or-later
//! The oven after the build (docs/design/additive.md, "In the oven"): hot
//! metal creeps, and a stress it is held against goes with it. All of the part
//! has one temperature. On its plate it keeps its shape and loses its
//! stresses; cut off it moves as they go.
//!
//! In each step a cube creeps as if it were held at its length, at the stress
//! in the middle of the step; then the whole takes that up.

use crate::build::{Filled, Sum};
use crate::plastic::Yield;
use crate::release::{holds, only_part, weights};
use crate::{von_mises, Built, Grid, PrintError, Released, Stays};
use kangal_topology::elastic::{Hold, Model, Solver};

/// A step takes away this part of the highest stress at most.
const TAKEN: f64 = 0.1;
/// A step in which less goes needs no solution.
const LITTLE: f64 = 1e-4;
/// K between two steps at most.
const APART: f64 = 10.0;
const STEPS: usize = 2000;
/// Halvings of a range that is looked through.
const HALVINGS: usize = 40;

/// The oven and what the material does in it.
pub struct Oven<'a> {
    /// Hours and K, by rising hours.
    pub course: Vec<[f64; 2]>,
    /// The creep strain after some more hours, from the strain so far, at a
    /// stress in MPa and a temperature in K: `(strain, stress, K, hours)`.
    pub creeps: &'a dyn Fn(f64, f64, f64, f64) -> f64,
    /// The yield strength at a temperature, MPa; `None`: that of the cold
    /// material.
    pub strength: Option<&'a dyn Fn(f64) -> f64>,
}

/// The largest `x` up to `most` that `is_small` takes; it takes 0.
fn largest(most: f64, is_small: impl Fn(f64) -> bool) -> f64 {
    if is_small(most) {
        return most;
    }
    let (mut low, mut high) = (0.0, most);
    for _ in 0..HALVINGS {
        let middle = 0.5 * (low + high);
        if is_small(middle) {
            low = middle;
        } else {
            high = middle;
        }
    }
    low
}

impl Oven<'_> {
    fn check(&self) -> Result<(), PrintError> {
        let rising = self.course.windows(2).all(|w| w[0][0] <= w[1][0]);
        let sound = |p: &[f64; 2]| p[0].is_finite() && p[1] > 0.0 && p[1].is_finite();
        if self.course.len() < 2 || !rising || !self.course.iter().all(sound) {
            return Err(PrintError::Value("the temperatures of the oven"));
        }
        Ok(())
    }

    /// How much a cube of the stress `stress` creeps in `hours` when it keeps
    /// its length.
    fn crept(&self, [so_far, stress]: [f64; 2], shear: f64, kelvin: f64, hours: f64) -> f64 {
        let grows = |more: f64| {
            let middle = stress - 1.5 * shear * more;
            (self.creeps)(so_far, middle, kelvin, hours) - so_far
        };
        largest(stress / (3.0 * shear), |more| grows(more) >= more)
    }

    /// Goes through the course with a body as it is held in `solver`.
    fn soak(
        &self,
        sum: &mut Sum,
        solver: &Solver,
        body: Filled,
        (cold, shear): (Option<Yield>, f64),
        stopped: &dyn Fn() -> bool,
    ) -> Result<f64, PrintError> {
        let shares = [body.share.to_vec()];
        let mut ready = solver.prepare(&shares, stopped)?;
        let count = sum.state.stress.len();
        let mut so_far = vec![0f64; count];
        let mut strain = vec![[0f32; 6]; count];
        let (mut over, mut steps) = (0f64, 0);
        for pair in self.course.windows(2) {
            let [[from, cool], [to, warm]] = [pair[0], pair[1]];
            let whole = to - from;
            let mut done = 0.0;
            while whole > 0.0 && done < whole * (1.0 - 1e-12) {
                steps += 1;
                if steps > STEPS {
                    return Err(PrintError::Value("the time in the oven"));
                }
                if stopped() {
                    return Err(PrintError::Stopped);
                }
                let pace = (warm - cool) / whole;
                let mut time = whole - done;
                if pace != 0.0 {
                    time = time.min(APART / pace.abs());
                }
                let kelvin = cool + pace * (done + 0.5 * time);
                let stress = |e: usize| von_mises(sum.state.stress[e].map(f64::from));
                let own = (0..count).filter(|e| body.share[*e] > 0.0);
                let worst = own
                    .map(|e| (stress(e), e))
                    .max_by(|a, b| a.0.total_cmp(&b.0));
                let Some((most, e)) = worst.filter(|w| w.0 > 0.0) else {
                    return Ok(over);
                };
                let taken = |time: f64| {
                    3.0 * shear * self.crept([so_far[e], most], shear, kelvin, time) / most
                };
                time = largest(time, |time| taken(time) <= TAKEN);
                if time <= 0.0 {
                    return Err(PrintError::Value("the creep of the material in the oven"));
                }
                done += time;
                let much = taken(time) > LITTLE;
                for (e, strain) in strain.iter_mut().enumerate() {
                    *strain = [0.0; 6];
                    let s = sum.state.stress[e].map(f64::from);
                    let even = von_mises(s);
                    if body.share[e] == 0.0 || even <= 0.0 {
                        continue;
                    }
                    let more = self.crept([so_far[e], even], shear, kelvin, time);
                    so_far[e] += more;
                    let mean = (s[0] + s[1] + s[2]) / 3.0;
                    *strain = std::array::from_fn(|i| {
                        let own = if i < 3 { s[i] - mean } else { 2.0 * s[i] };
                        (1.5 * more / even * own) as f32
                    });
                }
                if much {
                    sum.add(&mut ready, solver, body, &strain, stopped)?;
                }
                if let Some(cold) = cold {
                    let strength = self.strength.map_or(cold.strength, |of| of(kelvin));
                    let own = Yield {
                        strength: strength.min(cold.strength),
                        ..cold
                    };
                    let yields = |e: usize| (body.share[e] > 0.0).then_some(own);
                    over = sum.settle(&mut ready, solver, body, &yields, stopped)?;
                }
            }
        }
        Ok(over)
    }
}

impl Built {
    fn shear(&self) -> f64 {
        // Of a stiffness that is alike in every direction.
        self.material[5][5]
    }

    /// The build, still on its plate, after it was in the oven.
    pub fn in_oven(
        &self,
        grid: &Grid,
        oven: &Oven,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Built, PrintError> {
        oven.check()?;
        let mut model = Model::new(grid.frame);
        let [nx, ny, _] = grid.frame.dims;
        model.holds.push(Hold {
            nodes: (0..(nx + 1) * (ny + 1)).collect(),
            axes: [true; 3],
        });
        let solver = Solver::new(&model, &[self.material])?;
        let all = grid.laid(grid.part.len());
        let mut sum = Sum {
            state: self.last.clone(),
            inner: self.inner.clone(),
            whole: self.whole.clone(),
        };
        let body = Filled {
            part: &grid.part,
            laid: self.whole.is_some().then_some(&all[..]),
            share: &all,
        };
        let own = (self.yields, self.shear());
        let over = oven.soak(&mut sum, &solver, body, own, stopped)?;
        Ok(Built {
            last: sum.state,
            inner: sum.inner,
            whole: sum.whole,
            over: self.over.max(over),
            ..self.clone()
        })
    }
}

impl Released {
    /// The part cut off, after it was in the oven. `built` is what it was cut
    /// from.
    pub fn in_oven(
        &self,
        grid: &Grid,
        built: &Built,
        stays: &Stays,
        oven: &Oven,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Released, PrintError> {
        oven.check()?;
        let mut model = Model::new(grid.frame);
        let is_part = weights(&model, &grid.part);
        model.holds = holds(&model, &is_part, stays)?;
        let solver = Solver::new(&model, &[built.material])?;
        let mut sum = Sum {
            state: self.state.clone(),
            inner: self.inner.clone(),
            whole: None,
        };
        let body = Filled {
            part: &grid.part,
            laid: None,
            share: &grid.part,
        };
        let own = (built.yields, built.shear());
        let over = oven.soak(&mut sum, &solver, body, own, stopped)?;
        only_part(&model, &is_part, stays, &mut sum.state.moved);
        Ok(Released {
            state: sum.state,
            inner: sum.inner,
            over: self.over.max(over),
            ..self.clone()
        })
    }
}
