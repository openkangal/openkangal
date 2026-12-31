// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the space beyond the round side of the room asks of each part of the
//! field by itself. Design: `docs/design/electro.md`, "The open outside".
//!
//! The matrix holds one simple rule for all of the round side, exact for the
//! lowest parts of the field. The next ones are told apart on the round side
//! itself, as the waves of Fourier around a column and the surface harmonics
//! on a ball, and each gets what the rule leaves out. That joins all unknowns
//! of the round side with each other, so it stays out of the matrix: an
//! iteration led by the factor of the matrix takes it in after a few steps.

use crate::direct::Numbering;
use crate::far::{column, Parity};
use crate::{ElectroMesh, Outside};
use kangal_field::vec3::{norm, V3};
use kangal_linsolve::{Csr, Operator};
use std::ops::{AddAssign, Mul};

/// The highest order told apart around a column and on a ball. The parts of
/// order `m` reach the round side of a room twice as large as its bodies with
/// `1/2^m` of their strength, and what comes back of them has that again.
const MOST_AROUND: usize = 5;
const MOST_ON_BALL: usize = 3;

/// A pattern shorter than this part of what it was made from is one of those
/// before it.
const NEW: f64 = 1e-3;

/// A point of the round side.
pub(crate) struct Place {
    /// Its direction from the middle, of length 1.
    pub at: V3,
    /// Its share of the area, mm².
    pub weight: f64,
    /// The value there for 1 in each unknown.
    pub own: Vec<(usize, f64)>,
}

/// One pattern on the round side.
struct Part {
    /// How much is added for a square of its strength.
    more: f64,
    /// Its strength for 1 in each unknown.
    of: Vec<(u32, f64)>,
}

/// What is added to the matrix, a term for each pattern.
#[derive(Default)]
pub(crate) struct Beyond {
    parts: Vec<Part>,
}

/// A surface harmonic on a ball of radius 1: its order, whether it changes its
/// sign with x, y and z, and its values.
type Harmonic = (usize, [bool; 3], fn(V3) -> f64);

const HARMONICS: [Harmonic; 16] = [
    (0, [false, false, false], |_| 1.0),
    (1, [true, false, false], |p| p[0]),
    (1, [false, true, false], |p| p[1]),
    (1, [false, false, true], |p| p[2]),
    (2, [true, true, false], |p| p[0] * p[1]),
    (2, [false, true, true], |p| p[1] * p[2]),
    (2, [true, false, true], |p| p[2] * p[0]),
    (2, [false; 3], |p| p[0] * p[0] - p[1] * p[1]),
    (2, [false; 3], |p| 3.0 * p[2] * p[2] - 1.0),
    (3, [true, true, true], |p| p[0] * p[1] * p[2]),
    (3, [true, false, false], |p| {
        p[0] * (5.0 * p[0] * p[0] - 3.0)
    }),
    (3, [false, true, false], |p| {
        p[1] * (5.0 * p[1] * p[1] - 3.0)
    }),
    (3, [false, false, true], |p| {
        p[2] * (5.0 * p[2] * p[2] - 3.0)
    }),
    (3, [true, false, false], |p| {
        p[0] * (p[1] * p[1] - p[2] * p[2])
    }),
    (3, [false, true, false], |p| {
        p[1] * (p[2] * p[2] - p[0] * p[0])
    }),
    (3, [false, false, true], |p| {
        p[2] * (p[0] * p[0] - p[1] * p[1])
    }),
];

/// The patterns the flat sides of the room allow, the lowest first, each with
/// its order and its values at `places`.
fn patterns(parity: &Parity, outside: &Outside, places: &[Place]) -> Vec<(usize, Vec<f64>)> {
    let mut out: Vec<(usize, Vec<f64>)> = Vec::new();
    if outside.dimensions() == 3 {
        for (order, odd, value) in HARMONICS {
            if order <= MOST_ON_BALL && (0..3).all(|k| parity.allows(k, odd[k])) {
                out.push((order, places.iter().map(|p| value(p.at)).collect()));
            }
        }
        return out;
    }
    let Some(axis) = column(outside) else {
        return out;
    };
    let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
    for order in 0..=MOST_AROUND {
        let turned = |p: &Place| order as f64 * p.at[v].atan2(p.at[u]);
        // The cosine is even in v, the sine odd; together they change with u
        // as the order says.
        if parity.allows(v, false) && parity.allows(u, order % 2 == 1) {
            out.push((order, places.iter().map(|p| turned(p).cos()).collect()));
        }
        if order > 0 && parity.allows(v, true) && parity.allows(u, order % 2 == 0) {
            out.push((order, places.iter().map(|p| turned(p).sin()).collect()));
        }
    }
    out
}

impl Beyond {
    /// `more`: what is added for the square of a part of an order, over what
    /// the matrix has for it; `size`: the number of unknowns.
    pub fn of(
        mesh: &ElectroMesh,
        outside: &Outside,
        places: &[Place],
        size: usize,
        more: impl Fn(usize) -> f64,
    ) -> Beyond {
        let product = |a: &[f64], b: &[f64]| -> f64 {
            let both = a.iter().zip(b).zip(places);
            both.map(|((a, b), p)| a * b * p.weight).sum()
        };
        let parity = Parity::of(mesh, outside);
        let (mut known, mut parts): (Vec<Vec<f64>>, _) = (Vec::new(), Vec::new());
        for (order, mut values) in patterns(&parity, outside, places) {
            let first = product(&values, &values).sqrt();
            // Square to each other on the triangles too, which are not round.
            for k in &known {
                let common = product(k, &values);
                values.iter_mut().zip(k).for_each(|(v, k)| *v -= common * k);
            }
            let left = product(&values, &values).sqrt();
            if !(left > NEW * first) {
                continue;
            }
            values.iter_mut().for_each(|v| *v /= left);
            let more = more(order);
            if more != 0.0 {
                let mut of = vec![0.0; size];
                for (p, v) in places.iter().zip(&values) {
                    p.own.iter().for_each(|(i, n)| of[*i] += p.weight * v * n);
                }
                parts.push(Part {
                    more,
                    of: sparse(of.into_iter().enumerate()),
                });
            }
            known.push(values);
        }
        Beyond { parts }
    }

    pub fn is_empty(&self) -> bool {
        self.parts.is_empty()
    }

    /// The same between the free unknowns.
    pub fn inner(&self, numbers: &Numbering) -> Beyond {
        let inner = |p: &Part| {
            let free = p.of.iter();
            Part {
                more: p.more,
                of: free
                    .filter_map(|(i, v)| Some((numbers.place[*i as usize]?, *v)))
                    .collect(),
            }
        };
        Beyond {
            parts: self.parts.iter().map(inner).collect(),
        }
    }

    /// Adds `times` its product with `x` to `y`; gives `x` times the product.
    pub fn add<T>(&self, times: f64, x: &[T], y: &mut [T]) -> T
    where
        T: Copy + Default + AddAssign + Mul<f64, Output = T> + Mul<Output = T>,
    {
        let mut out = T::default();
        for p in &self.parts {
            let mut strength = T::default();
            for (i, v) in &p.of {
                strength += x[*i as usize] * *v;
            }
            for (i, v) in &p.of {
                y[*i as usize] += strength * (times * p.more * v);
            }
            out += strength * strength * p.more;
        }
        out
    }
}

fn sparse(all: impl Iterator<Item = (usize, f64)>) -> Vec<(u32, f64)> {
    all.filter(|(_, v)| *v != 0.0)
        .map(|(i, v)| (i as u32, v))
        .collect()
}

/// A matrix with what is added to it.
pub(crate) struct Joined<'a> {
    pub matrix: &'a Csr,
    pub beyond: &'a Beyond,
}

impl Operator for Joined<'_> {
    fn size(&self) -> usize {
        self.matrix.nrows
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) {
        self.matrix.matvec(x, y);
        self.beyond.add(1.0, x, y);
    }
}

/// The way from the middle of the room to a point of its round side, across a
/// column, of length 1.
pub(crate) fn direction(outside: &Outside, middle: V3, p: V3) -> V3 {
    let axis = column(outside);
    let way = [0, 1, 2].map(|k| match axis == Some(k) {
        true => 0.0,
        false => p[k] - middle[k],
    });
    let length = norm(way);
    way.map(|w| w / length)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// No two share anything, and each changes its sign as it says.
    #[test]
    fn the_patterns_on_a_ball_are_square_to_each_other() {
        const N: usize = 60;
        let mut points = Vec::new();
        for i in 0..N {
            // Even in height is even in area.
            for j in 0..N {
                let z = -1.0 + (2.0 * i as f64 + 1.0) / N as f64;
                let turn = std::f64::consts::TAU * j as f64 / N as f64;
                let r = (1.0 - z * z).sqrt();
                points.push([r * turn.cos(), r * turn.sin(), z]);
            }
        }
        let mean = |f: &dyn Fn(V3) -> f64| -> f64 {
            points.iter().map(|p| f(*p)).sum::<f64>() / points.len() as f64
        };
        for (a, (_, odd, f)) in HARMONICS.iter().enumerate() {
            for k in 0..3 {
                let p = [0.3, 0.5, -0.7];
                let mut q = p;
                q[k] = -q[k];
                let sign = if odd[k] { -1.0 } else { 1.0 };
                assert!((f(q) - sign * f(p)).abs() < 1e-15, "{a} {k}");
            }
            for (b, (_, _, g)) in HARMONICS.iter().enumerate().take(a) {
                let common = mean(&|p| f(p) * g(p));
                assert!(common.abs() < 2e-3, "{a} {b}: {common}");
            }
        }
    }
}
