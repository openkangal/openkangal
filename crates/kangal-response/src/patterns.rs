// SPDX-License-Identifier: AGPL-3.0-or-later
//! From weights to values at nodes: sums of patterns, and what is measured
//! on them. Every pattern has the same count of numbers, such as three per
//! node; an empty one counts as zero.

use crate::{Combination, Complex, Frame, Quantity, ResponseError, Symmetric, Transient};

/// How the numbers of a node make one value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// Each number for itself, without its sign.
    Single,
    /// The length of a vector of three.
    Length,
    /// The von Mises stress of `xx yy zz yz xz xy`.
    VonMises,
}

impl Form {
    /// Numbers that make one value.
    pub fn width(self) -> usize {
        match self {
            Form::Single => 1,
            Form::Length => 3,
            Form::VonMises => 6,
        }
    }

    /// The product whose square is the square of the value.
    pub fn product(self, a: &[f64], b: &[f64]) -> f64 {
        let sum = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
        match self {
            Form::Single | Form::Length => sum(a, b),
            Form::VonMises => {
                let cross = a[0] * (b[1] + b[2]) + a[1] * (b[0] + b[2]) + a[2] * (b[0] + b[1]);
                sum(&a[..3], &b[..3]) - 0.5 * cross + 3.0 * sum(&a[3..], &b[3..])
            }
        }
    }

    fn value(self, a: &[f64]) -> f64 {
        self.product(a, a).max(0.0).sqrt()
    }
}

pub(crate) fn fits(got: usize, expected: usize) -> Result<(), ResponseError> {
    if got == expected {
        Ok(())
    } else {
        Err(ResponseError::WrongLength {
            what: "the patterns",
            expected,
            got,
        })
    }
}

/// How many numbers a pattern has.
fn numbers(patterns: &[&[f64]], count: usize) -> Result<usize, ResponseError> {
    fits(patterns.len(), count)?;
    let longest = patterns.iter().map(|p| p.len()).max().unwrap_or(0);
    let mut filled = patterns.iter().filter(|p| !p.is_empty());
    match filled.find(|p| p.len() != longest) {
        Some(odd) => fits(odd.len(), longest).map(|()| longest),
        None => Ok(longest),
    }
}

/// The sum of the patterns times `weights`: the values at one time.
pub fn sum(patterns: &[&[f64]], weights: &[f64]) -> Result<Vec<f64>, ResponseError> {
    let mut out = vec![0.0; numbers(patterns, weights.len())?];
    add(patterns, weights, 0, &mut out);
    Ok(out)
}

/// Adds the numbers from `first` on to `out`.
fn add(patterns: &[&[f64]], weights: &[f64], first: usize, out: &mut [f64]) {
    for (p, w) in patterns.iter().zip(weights) {
        if *w != 0.0 && !p.is_empty() {
            let own = &p[first..first + out.len()];
            out.iter_mut().zip(own).for_each(|(o, p)| *o += w * p);
        }
    }
}

/// Values that swing together, each with its own phase:
/// `re cos(w t) - im sin(w t)`.
#[derive(Clone, Debug, PartialEq)]
pub struct Swing {
    pub re: Vec<f64>,
    pub im: Vec<f64>,
}

impl Swing {
    /// The sum of the patterns times complex weights.
    pub fn of(patterns: &[&[f64]], weights: &[Complex]) -> Result<Swing, ResponseError> {
        let part = |of: fn(&Complex) -> f64| weights.iter().map(of).collect::<Vec<_>>();
        Ok(Swing {
            re: sum(patterns, &part(|w| w.re))?,
            im: sum(patterns, &part(|w| w.im))?,
        })
    }

    /// The values at the angle `w t`.
    pub fn at(&self, angle: f64) -> Vec<f64> {
        let (s, c) = angle.sin_cos();
        let both = self.re.iter().zip(&self.im);
        both.map(|(re, im)| re * c - im * s).collect()
    }

    /// The largest value of each node over a turn. The parts of a vector or a
    /// stress need not have their largest at the same time; this is the
    /// largest of the whole.
    pub fn largest(&self, form: Form) -> Vec<f64> {
        let width = form.width();
        let nodes = self.re.chunks_exact(width).zip(self.im.chunks_exact(width));
        nodes
            .map(|(a, b)| {
                // The square is a mean and a wave of twice the frequency.
                let (aa, bb, ab) = (form.product(a, a), form.product(b, b), form.product(a, b));
                (0.5 * (aa + bb) + (0.5 * (aa - bb)).hypot(ab)).sqrt()
            })
            .collect()
    }

    /// The phase of each number, radians.
    pub fn phase(&self) -> Vec<f64> {
        let both = self.re.iter().zip(&self.im);
        both.map(|(re, im)| Complex::new(*re, *im).phase())
            .collect()
    }
}

/// The largest value of a node and at which time (its number) it is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Largest {
    pub value: f64,
    pub time: usize,
}

/// Numbers worked on at a time: small enough for the fast memory.
const PIECE: usize = 1536;

/// The largest value of every node over all times. Holds one number per node,
/// never the values of all times.
pub fn envelope(
    run: &Transient,
    patterns: &[&[f64]],
    form: Form,
    seen: (Quantity, Frame),
    stopped: &dyn Fn() -> bool,
) -> Result<Vec<Largest>, ResponseError> {
    let count = numbers(patterns, run.layout().count())?;
    let width = form.width();
    let weights: Vec<Vec<f64>> = (0..run.times.len())
        .map(|i| run.weights(i, seen.0, seen.1))
        .collect();
    let mut out = vec![Largest::default(); count / width];
    let mut work = [0.0; PIECE];
    for (piece, out) in out.chunks_mut(PIECE / width).enumerate() {
        if stopped() {
            return Err(ResponseError::Stopped);
        }
        let first = piece * (PIECE / width) * width;
        let own = &mut work[..out.len() * width];
        for (time, weights) in weights.iter().enumerate() {
            own.fill(0.0);
            add(patterns, weights, first, own);
            for (o, v) in out.iter_mut().zip(own.chunks_exact(width)) {
                let value = form.product(v, v);
                if value > o.value || value.is_nan() {
                    *o = Largest { value, time };
                }
            }
        }
    }
    out.iter_mut().for_each(|o| o.value = o.value.sqrt());
    Ok(out)
}

/// The root of the mean square of each node when the weights go together as
/// `together` says.
pub fn root_mean_square(
    patterns: &[&[f64]],
    together: &Symmetric,
    form: Form,
) -> Result<Vec<f64>, ResponseError> {
    let count = numbers(patterns, together.size())?;
    let width = form.width();
    let mut out = vec![0.0; count / width];
    for weights in together.roots() {
        let values = sum(patterns, &weights)?;
        for (o, v) in out.iter_mut().zip(values.chunks_exact(width)) {
            *o += form.product(v, v);
        }
    }
    out.iter_mut()
        .for_each(|o| *o = kangal_field::largest([*o]).sqrt());
    Ok(out)
}

/// The value of each node when its `parts` (one per mode) do not come at the
/// same time.
pub(crate) fn combined(
    parts: &[Vec<f64>],
    combination: Combination,
    form: Form,
    correlation: &Symmetric,
) -> Vec<f64> {
    let width = form.width();
    let count = parts.first().map_or(0, |p| p.len() / width);
    let node = |n: usize| {
        let of = |k: usize| &parts[k][n * width..(n + 1) * width];
        if combination == Combination::Sum {
            return (0..parts.len()).map(|k| form.value(of(k))).sum();
        }
        let mut square = 0.0;
        for i in 0..parts.len() {
            square += form.product(of(i), of(i));
            for j in 0..i {
                let together = correlation.at(i, j);
                if together != 0.0 {
                    let product = form.product(of(i), of(j));
                    let signed = combination != Combination::TenPercent;
                    square += 2.0 * together * if signed { product } else { product.abs() };
                }
            }
        }
        square.max(0.0).sqrt()
    };
    (0..count).map(node).collect()
}
