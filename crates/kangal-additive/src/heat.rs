// SPDX-License-Identifier: AGPL-3.0-or-later
//! How warm the part stays while it grows (docs/design/additive.md, "Hot
//! spots"): each layer of cubes brings its heat, which goes down to the
//! plate through what is there and off its free sides. The flash of the
//! beam or nozzle itself is not in it: this is what is left of it when the
//! next layer comes.
//!
//! Finite volumes, implicit in time (Patankar, "Numerical Heat Transfer and
//! Fluid Flow", chapter 4): a cube gives heat to its six neighbours by the
//! harmonic mean of what they conduct.

use crate::formula::RADIATION;
use crate::{Grid, Pace, PrintError};

/// Steps in which the time of a layer of cubes is gone through.
const STEPS: usize = 6;
const ROUNDS: usize = 4000;
const LEFT: f64 = 1e-7;
/// What radiates is asked again until nothing moves by more than this, K.
const SETTLED: f64 = 0.1;
const AGAIN: usize = 40;

/// What the material does with heat; the arguments are temperatures in K.
pub struct Heating<'a> {
    /// W/(mm·K)
    pub conducts: &'a dyn Fn(f64) -> f64,
    /// The heat that warms 1 mm³ by 1 K, J/(mm³·K).
    pub holds: &'a dyn Fn(f64) -> f64,
    /// The heat that stays in the part while it is laid down, W.
    pub power: f64,
    /// The plate, K: it stays as warm as this.
    pub plate: f64,
    /// The room, K, which is also how warm new material is laid down.
    pub room: f64,
    /// Heat that goes off every free side, W/(mm²·K).
    pub film: f64,
    /// How well a free side radiates into the room, 0 to 1. In a vacuum it is
    /// all there is.
    pub shines: f64,
}

impl Heating<'_> {
    /// What goes off a free side near `t`, W/mm²: `each` for each K, less
    /// `less`. What radiates is taken along its tangent.
    fn off(&self, t: f64) -> [f64; 2] {
        let shines = self.shines * RADIATION;
        let slope = 4.0 * shines * t.powi(3);
        let at = shines * (t.powi(4) - self.room.powi(4));
        [self.film + slope, self.film * self.room + slope * t - at]
    }
}

/// What comes out for each cube, K; the room where there is nothing.
#[derive(Clone, Debug, PartialEq)]
pub struct Warmth {
    /// When the layer after its own begins.
    pub next: Vec<f32>,
    /// The warmest it ever is, the flash of its own layer left out.
    pub most: Vec<f32>,
    /// For each layer of cubes its warmest place when the next one begins.
    pub layers: Vec<f64>,
}

/// The cubes there, as the solver sees them.
struct Cells<'a> {
    grid: &'a Grid,
    share: Vec<f64>,
    layers: usize,
}

/// One set of equations.
struct System {
    diagonal: Vec<f64>,
    /// To the next cube along x, y and z.
    links: [Vec<f64>; 3],
    strides: [usize; 3],
}

impl System {
    fn apply(&self, x: &[f64], y: &mut [f64]) {
        for (y, (d, x)) in y.iter_mut().zip(self.diagonal.iter().zip(x)) {
            *y = d * x;
        }
        for (links, stride) in self.links.iter().zip(self.strides) {
            for (e, g) in links.iter().enumerate().filter(|(_, g)| **g > 0.0) {
                y[e] -= g * x[e + stride];
                y[e + stride] -= g * x[e];
            }
        }
    }

    /// Conjugate gradients, each equation over its diagonal.
    fn solve(
        &self,
        right: &[f64],
        x: &mut [f64],
        stopped: &dyn Fn() -> bool,
    ) -> Result<(), PrintError> {
        let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
        let n = x.len();
        let mut q = vec![0.0; n];
        self.apply(x, &mut q);
        let mut r: Vec<f64> = right.iter().zip(&q).map(|(b, q)| b - q).collect();
        let whole = dot(right, right).sqrt().max(1e-300);
        let mut p = vec![0.0; n];
        let mut before = 1.0;
        for round in 0..ROUNDS {
            if round % 16 == 15 && stopped() {
                return Err(PrintError::Stopped);
            }
            if dot(&r, &r).sqrt() <= LEFT * whole {
                return Ok(());
            }
            let z: Vec<f64> = r.iter().zip(&self.diagonal).map(|(r, d)| r / d).collect();
            let now = dot(&r, &z);
            let keep = if round == 0 { 0.0 } else { now / before };
            before = now;
            p.iter_mut().zip(&z).for_each(|(p, z)| *p = z + keep * *p);
            self.apply(&p, &mut q);
            let way = now / dot(&p, &q);
            if !way.is_finite() {
                break;
            }
            x.iter_mut().zip(&p).for_each(|(x, p)| *x += way * p);
            r.iter_mut().zip(&q).for_each(|(r, q)| *r -= way * q);
        }
        Err(PrintError::Heat)
    }
}

impl Cells<'_> {
    /// The equations of a step of `time` seconds from the temperatures `t`,
    /// with `heat` W in the newest layer; and their right side. `near`: about
    /// where they end, for what radiates.
    fn system(
        &self,
        h: &Heating,
        [t, near]: [&[f64]; 2],
        time: f64,
        heat: f64,
    ) -> (System, Vec<f64>) {
        let [nx, ny, _] = self.grid.frame.dims;
        let cell = self.grid.frame.cell;
        let strides = [1, nx, nx * ny];
        let n = self.share.len();
        let conducts: Vec<f64> = t.iter().map(|t| (h.conducts)(*t)).collect();
        let mut diagonal = vec![1.0; n];
        let mut right = vec![h.room; n];
        let mut links = [vec![0.0; n], vec![0.0; n], vec![0.0; n]];
        let newest = (self.layers - 1) * nx * ny;
        let laid: f64 = self.share[newest..].iter().sum();
        for e in 0..n {
            let own = self.share[e];
            if own == 0.0 {
                continue;
            }
            let store = (h.holds)(t[e]) * own * cell.powi(3) / time;
            diagonal[e] = store;
            right[e] = store * t[e];
            if e >= newest {
                right[e] += heat * own / laid;
            }
        }
        for e in (0..n).filter(|e| self.share[*e] > 0.0) {
            let at = self.grid.frame.cube(e);
            let most = [nx, ny, self.layers];
            for a in 0..3 {
                let next = (at[a] + 1 < most[a]).then(|| e + strides[a]);
                let next = next.filter(|f| self.share[*f] > 0.0);
                if let Some(f) = next {
                    let [i, j] = [e, f].map(|e| conducts[e] * self.share[e]);
                    let g = cell * 2.0 * i * j / (i + j);
                    links[a][e] = g;
                    diagonal[e] += g;
                    diagonal[f] += g;
                }
                let before = at[a] > 0 && self.share[e - strides[a]] > 0.0;
                let mut free = usize::from(next.is_none()) + usize::from(!before);
                if a == 2 && at[2] == 0 {
                    free -= 1;
                    // Half a cube of the way to the plate.
                    let g = 2.0 * cell * conducts[e] * self.share[e];
                    diagonal[e] += g;
                    right[e] += g * h.plate;
                }
                let sides = cell * cell * free as f64 * self.share[e];
                let [each, less] = h.off(near[e]);
                diagonal[e] += each * sides;
                right[e] += less * sides;
            }
        }
        let system = System {
            diagonal,
            links,
            strides,
        };
        (system, right)
    }
}

/// The heat of a build that goes on layer by layer.
pub struct Heater<'a> {
    grid: &'a Grid,
    pace: &'a Pace,
    h: &'a Heating<'a>,
    /// Of the cubes there, K.
    now: Vec<f64>,
    out: Warmth,
}

impl<'a> Heater<'a> {
    pub fn new(
        grid: &'a Grid,
        pace: &'a Pace,
        h: &'a Heating<'a>,
    ) -> Result<Heater<'a>, PrintError> {
        if !pace.is_sound() {
            return Err(PrintError::Value("the speed"));
        }
        let above = |v: f64| v > 0.0 && v.is_finite();
        let sound = |f: &dyn Fn(f64) -> f64| above(f(h.room)) && above(f(h.plate));
        let finite = [h.room, h.plate, h.power, h.film, h.shines];
        let finite = finite.iter().all(|v| v.is_finite());
        if !(finite && sound(h.conducts) && sound(h.holds) && h.power >= 0.0 && h.film >= 0.0)
            || !(0.0..=1.0).contains(&h.shines)
        {
            return Err(PrintError::Value("a value for the heat"));
        }
        Ok(Heater {
            grid,
            pace,
            h,
            now: Vec::new(),
            out: Warmth {
                next: vec![h.room as f32; grid.part.len()],
                most: vec![h.room as f32; grid.part.len()],
                layers: Vec::new(),
            },
        })
    }

    /// Lays the next layer of cubes: the temperatures of all cubes there when
    /// the one after it begins, K.
    pub fn go_on(&mut self, stopped: &dyn Fn() -> bool) -> Result<&[f64], PrintError> {
        if stopped() {
            return Err(PrintError::Stopped);
        }
        let (grid, h) = (self.grid, self.h);
        let (k, layer) = (self.out.layers.len(), grid.layer());
        let count = (k + 1) * layer;
        self.now.resize(count, h.room);
        let t = &mut self.now;
        let own = grid.part[..count].iter().zip(&grid.support);
        let cells = Cells {
            grid,
            share: own.map(|(p, s)| f64::from((p + s).min(1.0))).collect(),
            layers: k + 1,
        };
        let [laying, pause] = self.pace.times(grid, k);
        let time = laying + pause;
        if laying > 0.0 && time > 0.0 {
            // A layer of cubes is many layers of the printer, each with its
            // pause: the heat comes evenly.
            let heat = h.power * laying / time;
            for _ in 0..STEPS {
                let before = t.clone();
                for round in 1..=AGAIN {
                    let near = t.clone();
                    let step = time / STEPS as f64;
                    let (system, right) = cells.system(h, [&before, &near], step, heat);
                    system.solve(&right, t, stopped)?;
                    let moved = t.iter().zip(&near).map(|(a, b)| (a - b).abs());
                    if h.shines == 0.0 || moved.fold(0.0, kangal_field::larger) < SETTLED {
                        break;
                    }
                    if round == AGAIN {
                        return Err(PrintError::Heat);
                    }
                }
                for (most, t) in self.out.most.iter_mut().zip(t.iter()) {
                    *most = most.max(*t as f32);
                }
            }
        }
        let new = k * layer..count;
        for (next, t) in self.out.next[new.clone()].iter_mut().zip(&t[new.clone()]) {
            *next = *t as f32;
        }
        let there = new.filter(|e| cells.share[*e] > 0.0).map(|e| t[e]);
        self.out.layers.push(there.fold(h.room, f64::max));
        Ok(&self.now)
    }

    /// What came out.
    pub fn done(self) -> Warmth {
        self.out
    }
}

/// Goes through the build of `grid` at `pace`.
pub fn heat(
    grid: &Grid,
    pace: &Pace,
    h: &Heating,
    stopped: &dyn Fn() -> bool,
) -> Result<Warmth, PrintError> {
    let mut heater = Heater::new(grid, pace, h)?;
    for _ in 0..grid.layers() {
        heater.go_on(stopped)?;
    }
    Ok(heater.done())
}
