// SPDX-License-Identifier: AGPL-3.0-or-later
//! How much light goes into each order of a grating: the waves in and about
//! its grooves, all orders at once (docs/design/light-waves.md, "Grooves").
//! The light comes square to the grooves; its field is a sum over the orders,
//! and the grooves are cut into layers, in each of which the index depends on
//! the place across them alone.
//!
//! The time factor is exp(-iωt), as in [`crate::layers`]. Lengths in nm.

mod dense;

use crate::error::OpticsError;
use crate::layers::Swing;
use dense::Matrix;
use kangal_response::Complex;
use std::f64::consts::{PI, TAU};

/// A layer of the grooves is made of these.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cell {
    pub index: Complex,
    /// Where it begins and ends, in parts of the period.
    pub from: f64,
    pub to: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    /// nm.
    pub thick: f64,
    pub cells: Vec<Cell>,
}

/// The outline of the grooves over one period.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Outline {
    /// Bars with upright sides; the part of the period they fill.
    Bars(f64),
    /// Teeth that rise along x and fall upright.
    Saw,
    /// Teeth that rise and fall alike.
    Tooth,
    /// A sine.
    Round,
}

/// Slices of an outline with slanted sides.
pub const SLICES: usize = 16;

/// Grooves in the face of a body: `above` fills them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grooves {
    pub outline: Outline,
    /// nm.
    pub deep: f64,
    pub above: f64,
    pub below: Complex,
}

impl Grooves {
    /// Its layers, the uppermost first.
    pub fn layers(&self, slices: usize) -> Vec<Layer> {
        let slices = match self.outline {
            Outline::Bars(_) => 1,
            _ => slices.max(1),
        };
        let above = Complex::from(self.above);
        let of = |i: usize| {
            // From the top, in parts of the depth.
            let down = (i as f64 + 0.5) / slices as f64;
            let [from, to] = match self.outline {
                Outline::Bars(part) => [0.0, part],
                Outline::Saw => [1.0 - down, 1.0],
                Outline::Tooth => [0.5 * (1.0 - down), 0.5 * (1.0 + down)],
                Outline::Round => {
                    let half = (1.0 - down).sqrt().asin() / PI;
                    [half, 1.0 - half]
                }
            };
            let cell = |index, from, to| Cell { index, from, to };
            Layer {
                thick: self.deep / slices as f64,
                cells: vec![
                    cell(above, 0.0, from),
                    cell(self.below, from, to),
                    cell(above, to, 1.0),
                ],
            }
        };
        (0..slices).map(of).collect()
    }
}

/// Light on layers with grooves.
#[derive(Clone, Debug, PartialEq)]
pub struct Grating {
    pub period: f64,
    pub above: f64,
    pub below: Complex,
    /// The uppermost first.
    pub layers: Vec<Layer>,
    /// The angle of the light in the medium above; it leans towards x.
    pub angle: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Order {
    /// It leans towards x when it is above 0 and the light comes upright.
    pub number: i32,
    /// n·sin of its angle.
    pub along: f64,
    /// Its part of the light, thrown back and let through; into a body that
    /// swallows light: what goes in.
    pub back: f64,
    pub on: f64,
}

/// The parts of the light and how sure they are.
#[derive(Clone, Debug, PartialEq)]
pub struct Shares {
    /// By rising number, those alone that carry light.
    pub orders: Vec<Order>,
    /// Orders to each side that were in the sum.
    pub sum: usize,
    /// How much the largest change of a share was when their number was
    /// doubled last.
    pub changed: f64,
}

impl Shares {
    pub fn total(&self) -> f64 {
        self.orders.iter().map(|o| o.back + o.on).sum()
    }

    pub fn of(&self, number: i32) -> Option<&Order> {
        self.orders.iter().find(|o| o.number == number)
    }
}

/// Orders to each side beyond which the sum takes too long.
pub const MOST_ORDERS: usize = 48;
/// A share is told from nothing above this.
const LEAST: f64 = 1e-12;

impl Grating {
    fn sound(&self, nm: f64) -> Result<(), OpticsError> {
        let own = [nm, self.period, self.above];
        if !own.iter().all(|v| v.is_finite() && *v > 0.0) {
            return Err(OpticsError::Value("a size of the grating"));
        }
        if self.angle.abs() >= 0.5 * PI {
            return Err(OpticsError::Value("the angle of the light"));
        }
        let indices = self.layers.iter().flat_map(|l| &l.cells).map(|c| c.index);
        for n in indices.chain([self.below]) {
            let own = n.is_finite() && n.im >= 0.0 && n.amplitude() > 0.0;
            if !own {
                return Err(OpticsError::Value("an index of the grating"));
            }
        }
        Ok(())
    }

    /// The largest index there is.
    fn densest(&self) -> f64 {
        let cells = self.layers.iter().flat_map(|l| &l.cells);
        let all = cells.map(|c| c.index.amplitude());
        all.fold(self.above.max(self.below.amplitude()), f64::max)
    }

    /// The parts of the light, with twice as many orders in the sum until the
    /// largest change of a share is below `near`. When [`MOST_ORDERS`] are not
    /// enough the last answer comes back with the change it still had.
    pub fn settled(
        &self,
        nm: f64,
        swing: Swing,
        near: f64,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Shares, OpticsError> {
        self.sound(nm)?;
        let first = 3 + (2.0 * self.densest() * self.period / nm).ceil() as usize;
        if first > MOST_ORDERS {
            return Err(OpticsError::Value(
                "the period, so many wavelengths that rays tell more,",
            ));
        }
        let mut last = self.shares(nm, swing, first)?;
        loop {
            if stopped() {
                return Err(OpticsError::Stopped);
            }
            let next = (2 * last.sum).min(MOST_ORDERS);
            if next == last.sum {
                return Ok(last);
            }
            let mut now = self.shares(nm, swing, next)?;
            let zero = |n: i32| Order {
                number: n,
                along: 0.0,
                back: 0.0,
                on: 0.0,
            };
            let off = now.orders.iter().map(|o| {
                let was = last.of(o.number).copied().unwrap_or(zero(o.number));
                (o.back - was.back).abs().max((o.on - was.on).abs())
            });
            now.changed = off.fold(f64::NEG_INFINITY, f64::max);
            if now.changed < near {
                return Ok(now);
            }
            last = now;
        }
    }

    /// The parts of the light with `q` orders to each side in the sum.
    pub fn shares(&self, nm: f64, swing: Swing, q: usize) -> Result<Shares, OpticsError> {
        self.sound(nm)?;
        let mut period = self.period / nm;
        let sin = self.above * self.angle.sin();
        let q = q as i32;
        let along = |period: f64| (-q..=q).map(move |m| sin + f64::from(m) / period);
        // An order that just appears runs along the face, where its field has
        // no limit: a hair beside it.
        let runs = |v: f64| {
            let ends = [Complex::from(self.above), self.below];
            let near = |n: Complex| (n * n - Complex::from(v * v)).amplitude() < 1e-9;
            ends.into_iter().any(near)
        };
        if along(period).any(runs) {
            period *= 1.0 + 1e-6;
        }
        let along: Vec<f64> = along(period).collect();
        let squares: Vec<Complex> = along.iter().map(|v| Complex::from(v * v)).collect();
        let admits = |n: Complex| -> Vec<Complex> {
            let lean = squares.iter().map(|k| (n * n - *k).root());
            match swing {
                Swing::Across => lean.collect(),
                Swing::Within => lean.map(|v| v / (n * n)).collect(),
            }
        };
        let above = admits(Complex::from(self.above));
        let below = admits(self.below);
        let one = Matrix::one(along.len());
        // From the lowest layer up only what gets smaller is used.
        let mut under = Matrix::diagonal(&below);
        let mut through = one.clone();
        for layer in self.layers.iter().rev().filter(|l| l.thick > 0.0) {
            let (values, w, v) = waves(layer, &along, &squares, swing)?;
            let far = TAU * layer.thick / nm;
            let fades: Vec<Complex> = values
                .iter()
                .map(|q| (Complex::I * *q * far).exp())
                .collect();
            let met = under.times(&w);
            let up = met.plus(&v).solved(&v.minus(&met).columns_times(&fades))?;
            let back = up.rows_times(&fades);
            let top = w.times(&one.plus(&back)).inverse()?;
            let lower = w.times(&Matrix::diagonal(&fades).plus(&up));
            through = through.times(&lower).times(&top);
            under = v.times(&one.minus(&back)).times(&top);
        }
        let middle = q as usize;
        let mut comes = vec![Complex::ZERO; along.len()];
        comes[middle] = Complex::ONE;
        let left = Matrix::diagonal(&above).plus(&under);
        let right = Matrix::diagonal(&above).minus(&under);
        let back = left.inverse()?.on(&right.on(&comes));
        let field: Vec<Complex> = back.iter().zip(&comes).map(|(r, e)| *r + *e).collect();
        let on = through.on(&field);
        let whole = above[middle].re;
        let part = |f: &[Complex], y: &[Complex], i: usize| f[i].along(f[i]) * y[i].re / whole;
        let mut orders = Vec::new();
        for (i, number) in (-q..=q).enumerate() {
            let own = Order {
                number,
                along: along[i],
                back: part(&back, &above, i),
                on: part(&on, &below, i),
            };
            if !(own.back.is_finite() && own.on.is_finite()) {
                return Err(OpticsError::Search(
                    "the waves in the grooves have no answer".to_owned(),
                ));
            }
            if own.back + own.on > LEAST {
                orders.push(own);
            }
        }
        Ok(Shares {
            orders,
            sum: middle,
            changed: f64::INFINITY,
        })
    }
}

/// The parts of what `of` makes of the index over a period, at each distance of
/// two orders, as a matrix.
fn parts(layer: &Layer, count: usize, of: impl Fn(Complex) -> Complex) -> Matrix {
    let part = |h: i64| {
        layer.cells.iter().fold(Complex::ZERO, |s, c| {
            let size = if h == 0 {
                Complex::from(c.to - c.from)
            } else {
                let turned = |x: f64| Complex::turned(-TAU * h as f64 * x);
                let whole = Complex::new(0.0, -TAU * h as f64);
                (turned(c.to) - turned(c.from)) / whole
            };
            s + of(c.index * c.index) * size
        })
    };
    let far = count as i64 - 1;
    let all: Vec<Complex> = (-far..=far).map(part).collect();
    Matrix::of(count, |i, k| all[(i as i64 - k as i64 + far) as usize])
}

/// The waves that go through a layer without changing their shape: how fast
/// each swings downwards, its electric and its magnetic field (or the other
/// way round) by orders.
///
/// Where the field is square to the sides of the grooves the inverse of the
/// index is what is summed: the product of two jumps that is smooth itself
/// converges only so (L. Li, J. Opt. Soc. Am. A 13, 1870, 1996).
fn waves(
    layer: &Layer,
    along: &[f64],
    squares: &[Complex],
    swing: Swing,
) -> Result<(Vec<Complex>, Matrix, Matrix), OpticsError> {
    let n = along.len();
    let index = parts(layer, n, |e| e);
    let roots = |v: Vec<Complex>| -> Vec<Complex> { v.into_iter().map(Complex::root).collect() };
    match swing {
        Swing::Across => {
            let (values, w) = index.minus(&Matrix::diagonal(squares)).eigen()?;
            let values = roots(values);
            let v = w.columns_times(&values);
            Ok((values, w, v))
        }
        Swing::Within => {
            let turned = parts(layer, n, |e| Complex::ONE / e);
            let along: Vec<Complex> = along.iter().map(|v| Complex::from(*v)).collect();
            let inner = index.solved(&Matrix::diagonal(&along))?.rows_times(&along);
            let left = Matrix::one(n).minus(&inner);
            let (values, w) = turned.solved(&left)?.eigen()?;
            let values = roots(values);
            let v = turned.times(&w).columns_times(&values);
            Ok((values, w, v))
        }
    }
}

/// The share of order `m` behind coarse grooves cut as a saw that is one wave
/// deep at `nm0`, by the thin rule: for periods above some twenty waves.
/// `n`: the index less that of the medium beside it, at `nm0` and at `nm`.
pub fn thin_rule(order: i32, nm0: f64, nm: f64, n: [f64; 2]) -> f64 {
    let x = PI * (f64::from(order) - nm0 * n[1] / (nm * n[0]));
    if x == 0.0 {
        1.0
    } else {
        (x.sin() / x).powi(2)
    }
}

#[cfg(test)]
mod tests;
