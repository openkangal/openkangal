// SPDX-License-Identifier: AGPL-3.0-or-later
//! An endless row of thin plates in a stream of even density: the problem of
//! Whitehead (R&M 3254, 1960), solved by a series for the load with the sum
//! over the row in closed form.
//!
//! The load `g = (p_below - p_above) / (rho W)` of a plate and of the same
//! ones beside it blows on its middle line with `-int g(xi) H(x - xi) dxi`,
//! `H(x) = K(x) - i k exp(-i k x) int_-inf^x K(t) exp(i k t) dt`: `K` is the
//! speed made by a row of whirls, the second part that of their wakes. That
//! must be what the plate moves by itself. Of `H` the part of the plate's own
//! whirl, `(1/x - i k ln|x|) / (2 pi)`, is integrated by hand.

use super::{alone, Push, Pushes, FASTEST};
use crate::round::dense::solve;
use crate::{Complex, ResponseError};
use std::f64::consts::{LN_2, PI, TAU};

/// Functions of the load.
const LOADS: usize = 24;
/// Places of the middle rule over the plate.
const PLACES: usize = 200;
/// Chebyshev polynomials for what is smooth in the kernel, and how far they
/// reach: places on a plate are at most 2 apart.
const SMOOTH: usize = 64;
const REACH: f64 = 2.5;
/// Plates further apart than so many half chords do not feel each other.
const FAR: f64 = 400.0;
/// Plates closer than this, square to the stream, are not worked out.
const CLOSEST: f64 = 0.3;
/// Rows that all swing alike push the stream to and fro as a whole, which
/// this sum does not have; a step this small (1 degree) stands for it.
const LEAST_STEP: f64 = PI / 180.0;

/// A row as each of its plates has it beside it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row {
    /// From plate to plate along the row, in half chords.
    pub distance: f64,
    /// From the axis of the wheel to the plate, rad, below a quarter turn;
    /// above 0 when the next plate stands further down the stream.
    pub stagger: f64,
    /// The next plate moves ahead by this, rad.
    pub step: f64,
}

/// `H` without the part of the own whirl.
struct Kernel {
    k: f64,
    /// Of `K(x) exp(i k x)` less `1 / (2 pi x)`, and of its integral.
    smooth: Vec<Complex>,
    grown: Vec<Complex>,
}

impl Row {
    /// The step in `[1, 359]` degrees.
    fn turns(&self) -> f64 {
        self.step
            .rem_euclid(TAU)
            .clamp(LEAST_STEP, TAU - LEAST_STEP)
    }

    /// The forces on a plate at `k = w b / W`, above 0 and up to
    /// [`FASTEST`].
    pub fn pushes(&self, k: f64) -> Result<Pushes, ResponseError> {
        if !(k > 0.0 && k <= FASTEST) {
            return Err(ResponseError::BadValue("so fast a swing in this stream"));
        }
        let gap = self.distance * self.stagger.cos();
        if !(gap.is_finite() && gap >= CLOSEST && self.step.is_finite()) {
            return Err(ResponseError::BadValue(
                "blades that stand closer than 0.15 of their chord",
            ));
        }
        if self.distance > FAR {
            return Ok(alone(k));
        }
        let at: Vec<f64> = (0..LOADS)
            .map(|i| (i as f64 + 0.5) * PI / LOADS as f64)
            .collect();
        let matrix = self.kernel(k).matrix(&at);
        let push = |blown: &dyn Fn(f64) -> Complex| -> Result<Push, ResponseError> {
            let right = at.iter().map(|t| blown(-t.cos())).collect();
            let a = solve(matrix.clone(), right)
                .ok_or(ResponseError::BadValue("the loads of the row"))?;
            Ok(Push {
                lift: (a[0] + a[1] * 0.5) * TAU,
                moment: (a[0] + a[2] * 0.5) * PI,
            })
        };
        Ok(Pushes {
            down: push(&|_| Complex::new(0.0, -k))?,
            turned: push(&|x| Complex::new(-1.0, -k * x))?,
            gust: push(&|x| Complex::turned(-k * x) * -1.0)?,
        })
    }

    /// The way from one plate to the next: along the stream the real part,
    /// across it the imaginary one.
    fn next(&self) -> Complex {
        Complex::new(self.stagger.sin(), self.stagger.cos()) * self.distance
    }

    /// The speed square to the plates at `x` in front of (below 0) or behind
    /// the whirls of the row, each of strength 1.
    fn blown(&self, x: f64) -> Complex {
        let (d, step) = (self.next(), self.turns());
        // sum over n of exp(i n step) / (z - n).
        let sum = |z: Complex| {
            let way = if z.im > 0.0 { 1.0 } else { -1.0 };
            let wave = if z.im > 0.0 { step } else { step - TAU };
            let grown = |c: f64| {
                let turn = Complex::I * z * c;
                Complex::turned(turn.im) * turn.re.exp()
            };
            Complex::I * (-way * TAU) * grown(wave) / (Complex::ONE - grown(way * TAU))
        };
        let part = |d: Complex| sum(Complex::from(x) / d) / d;
        (part(d) + part(d.conjugate())) * (0.25 / PI)
    }

    /// `int K(t) exp(i k t) dt` from far in front to [`REACH`] in front of
    /// the whirl: there `K` is a sum of waves that die out.
    fn before(&self, k: f64) -> Complex {
        let (d, step) = (self.next(), self.turns());
        let wave = |c: Complex| {
            let turn = Complex::I * c * -REACH;
            Complex::turned(turn.im) * turn.re.exp() / c
        };
        let mut sum = Complex::ZERO;
        for m in 0..10_000 {
            let m = f64::from(m);
            let up = Complex::from(step + TAU * m) / d + k.into();
            let down = Complex::from(step - TAU * (m + 1.0)) / d.conjugate() + k.into();
            let more = wave(down) / d.conjugate() - wave(up) / d;
            sum += more * 0.5;
            if more.amplitude() <= 1e-15 * sum.amplitude() {
                break;
            }
        }
        sum
    }

    fn kernel(&self, k: f64) -> Kernel {
        let n = SMOOTH;
        let angle = |i: usize| (i as f64 + 0.5) * PI / n as f64;
        let values: Vec<Complex> = (0..n)
            .map(|i| {
                let x = REACH * angle(i).cos();
                self.blown(x) * Complex::turned(k * x) - Complex::from(1.0 / (TAU * x))
            })
            .collect();
        let smooth: Vec<Complex> = (0..n)
            .map(|j| {
                let mut sum = Complex::ZERO;
                for (i, v) in values.iter().enumerate() {
                    sum += *v * (j as f64 * angle(i)).cos();
                }
                let weight = if j == 0 { 1.0 } else { 2.0 };
                sum * (weight / n as f64)
            })
            .collect();
        // The integral of T_j is (T_(j+1) / (j+1) - T_(j-1) / (j-1)) / 2.
        let own = |j: usize| smooth.get(j).copied().unwrap_or(Complex::ZERO);
        let mut grown = vec![Complex::ZERO; n + 1];
        for (j, g) in grown.iter_mut().enumerate().skip(1) {
            let below = if j == 1 { own(0) * 2.0 } else { own(j - 1) };
            *g = (below - own(j + 1)) * (0.5 * REACH / j as f64);
        }
        // Nothing yet at the front end, where T_j is 1 and -1 in turn.
        let mut start = self.before(k);
        for (j, g) in grown.iter().enumerate().skip(1) {
            let end = if j % 2 == 0 { 1.0 } else { -1.0 };
            start = start - *g * end;
        }
        grown[0] = start;
        Kernel { k, smooth, grown }
    }
}

/// The sum of `c_j T_j(x)`.
fn chebyshev(c: &[Complex], x: f64) -> Complex {
    let [mut a, mut b] = [Complex::ZERO; 2];
    for c in c[1..].iter().rev() {
        (a, b) = (*c + a * (2.0 * x) - b, a);
    }
    c[0] + a * x - b
}

/// Load `n` times the sine of the angle, as a sum of cosines: `[order,
/// weight]`.
fn cosines(n: usize) -> [(f64, f64); 2] {
    match n {
        0 => [(0.0, 2.0), (1.0, 2.0)],
        _ => [(n as f64 - 1.0, 1.0), (n as f64 + 1.0, -1.0)],
    }
}

impl Kernel {
    /// `H(x) - (1/x - i k ln|x|) / (2 pi)`.
    fn rest(&self, x: f64) -> Complex {
        let k = self.k;
        let at = x / REACH;
        let back = Complex::turned(-k * x);
        let far = x.abs().max(1e-300);
        let whirl = if x == 0.0 {
            Complex::new(0.0, -k)
        } else {
            (back - Complex::ONE) * (1.0 / x)
        };
        let logs = back * (far / REACH).ln() - Complex::from(far.ln());
        chebyshev(&self.smooth, at) * back - Complex::I * back * chebyshev(&self.grown, at) * k
            + (whirl - Complex::I * logs * k) * (1.0 / TAU)
    }

    /// The speed each load blows at the places `x = -cos t`, row by row.
    fn matrix(&self, at: &[f64]) -> Vec<Complex> {
        let part = PI / PLACES as f64;
        let places: Vec<f64> = (0..PLACES).map(|q| (q as f64 + 0.5) * part).collect();
        // The loads times their piece of the plate.
        let load = |n: usize, t: f64| match n {
            0 => 2.0 * (1.0 + t.cos()),
            _ => 2.0 * (n as f64 * t).sin() * t.sin(),
        };
        let loads: Vec<f64> = (0..LOADS)
            .flat_map(|n| places.iter().map(move |t| part * load(n, *t)))
            .collect();
        let mut out = Vec::with_capacity(at.len() * LOADS);
        for t in at {
            let rest: Vec<Complex> = (places.iter())
                .map(|q| self.rest(q.cos() - t.cos()))
                .collect();
            for (n, load) in loads.chunks_exact(PLACES).enumerate() {
                let mut sum = Complex::ZERO;
                for (r, w) in rest.iter().zip(load) {
                    sum += *r * *w;
                }
                for (m, weight) in cosines(n) {
                    let whirl = (m * t).sin() / t.sin();
                    let log = if m == 0.0 { LN_2 } else { (m * t).cos() / m };
                    sum += Complex::new(whirl, self.k * log) * (0.5 * weight);
                }
                out.push(sum * -1.0);
            }
        }
        out
    }
}
