// SPDX-License-Identifier: AGPL-3.0-or-later
//! When a rolled sheet yields, and which way it then flows.
//!
//! * Hill 1948 with the r-values: quadratic. It gives the widths and
//!   thicknesses well and the strengths across the rolling direction less so.
//! * Barlat, Brem, Yoon and others 2003 (Yld2000-2d): eight constants, found
//!   here from three strengths, three r-values and two values of a sheet
//!   pulled both ways; exponent 6 for body-centred metals (steel), 8 for
//!   face-centred ones (aluminium).
//!
//! Stresses are `[xx, yy, xy]` along and across the rolling direction, the
//! slopes work with strains whose shear is the whole angle.

use crate::SheetError;

type V3 = [f64; 3];

/// What tests along 0, 45 and 90 degrees to the rolling direction gave.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Directions {
    /// Yield stresses over that at 0 degrees.
    pub strength: V3,
    /// Strain across over strain through the thickness of a pulled strip.
    pub r: V3,
    /// Pulled alike both ways: the yield stress over that at 0 degrees, and
    /// the strain across the rolling direction over that along it.
    pub both: [f64; 2],
}

impl Default for Directions {
    fn default() -> Directions {
        Directions {
            strength: [1.0; 3],
            r: [1.0; 3],
            both: [1.0; 2],
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum YieldLaw {
    /// `xx² + 2 a xx yy + b yy² + c xy²` as `[a, b, c]`.
    Hill(V3),
    /// The two linear maps `[11, 12, 21, 22, 66]` and the exponent.
    Barlat {
        first: [f64; 5],
        second: [f64; 5],
        exponent: f64,
    },
}

impl Directions {
    /// The mean r-value.
    pub fn mean_r(&self) -> f64 {
        0.25 * (self.r[0] + 2.0 * self.r[1] + self.r[2])
    }

    fn check(&self) -> Result<(), SheetError> {
        let all = self.strength.iter().chain(&self.r).chain(&self.both);
        match all.into_iter().all(|v| v.is_finite() && *v > 0.0) {
            true => Ok(()),
            false => Err(SheetError::new(
                "r-values and the strengths beside that at 0 degrees are above zero",
            )),
        }
    }
}

impl YieldLaw {
    /// Hill 1948 from the r-values alone.
    pub fn hill(d: &Directions) -> Result<YieldLaw, SheetError> {
        d.check()?;
        let [r0, r45, r90] = d.r;
        let across = r90 * (1.0 + r0);
        Ok(YieldLaw::Hill([
            -r0 / (1.0 + r0),
            r0 * (1.0 + r90) / across,
            (r0 + r90) * (1.0 + 2.0 * r45) / across,
        ]))
    }

    /// The same in every direction: von Mises.
    pub fn even() -> YieldLaw {
        YieldLaw::Hill([-0.5, 1.0, 3.0])
    }

    /// Yld2000-2d that meets all eight values.
    pub fn barlat(d: &Directions, exponent: f64) -> Result<YieldLaw, SheetError> {
        d.check()?;
        if !(2.0..=20.0).contains(&exponent) {
            return Err(SheetError::new("the exponent lies between 2 and 20"));
        }
        let mut constants = [1.0; 8];
        let mut off = misses(&constants, d, exponent);
        for _ in 0..100 {
            if size(&off) < 1e-11 {
                return Ok(maps(&constants, exponent));
            }
            let step = newton(&constants, &off, d, exponent);
            let Some(step) = step else { break };
            let mut part = 1.0;
            let (next, left) = loop {
                let next: [f64; 8] = std::array::from_fn(|k| constants[k] + part * step[k]);
                let left = misses(&next, d, exponent);
                if size(&left) < size(&off) || part < 1e-4 {
                    break (next, left);
                }
                part *= 0.5;
            };
            (constants, off) = (next, left);
        }
        match size(&off) < 1e-8 {
            true => Ok(maps(&constants, exponent)),
            false => Err(SheetError::new(
                "no yield law of this kind meets all these r-values and strengths: take Hill, or \
                 look at the values",
            )),
        }
    }

    /// The even stress that yields alike, and how it changes with each part
    /// of the stress: the direction of flow.
    pub fn even_stress(&self, s: &V3) -> (f64, V3) {
        match self {
            YieldLaw::Hill([a, b, c]) => {
                let flow = [s[0] + a * s[1], a * s[0] + b * s[1], c * s[2]];
                let square = s[0] * flow[0] + s[1] * flow[1] + s[2] * flow[2];
                let size = square.max(0.0).sqrt();
                if size < 1e-12 {
                    return (0.0, [0.0; 3]);
                }
                (size, flow.map(|v| v / size))
            }
            YieldLaw::Barlat {
                first,
                second,
                exponent,
            } => barlat(s, first, second, *exponent),
        }
    }
}

fn size(v: &[f64; 8]) -> f64 {
    v.iter().map(|v| v * v).sum::<f64>().sqrt()
}

/// The maps from the eight constants.
fn maps(c: &[f64; 8], exponent: f64) -> YieldLaw {
    let [a1, a2, a3, a4, a5, a6, a7, a8] = *c;
    YieldLaw::Barlat {
        first: [2.0 * a1 / 3.0, -a1 / 3.0, -a2 / 3.0, 2.0 * a2 / 3.0, a7],
        second: [
            (-2.0 * a3 + 2.0 * a4 + 8.0 * a5 - 2.0 * a6) / 9.0,
            (a3 - 4.0 * a4 - 4.0 * a5 + 4.0 * a6) / 9.0,
            (4.0 * a3 - 4.0 * a4 - 4.0 * a5 + a6) / 9.0,
            (-2.0 * a3 + 8.0 * a4 + 2.0 * a5 - 2.0 * a6) / 9.0,
            a8,
        ],
        exponent,
    }
}

fn mapped(l: &[f64; 5], s: &V3) -> V3 {
    [
        l[0] * s[0] + l[1] * s[1],
        l[2] * s[0] + l[3] * s[1],
        l[4] * s[2],
    ]
}

/// Slopes of the mapped stress back to those of the stress.
fn back(l: &[f64; 5], g: &V3) -> V3 {
    [
        l[0] * g[0] + l[2] * g[1],
        l[1] * g[0] + l[3] * g[1],
        l[4] * g[2],
    ]
}

/// The radius of Mohr's circle and its slopes.
fn radius(x: &V3) -> (f64, V3) {
    let half = 0.5 * (x[0] - x[1]);
    let r = half.hypot(x[2]);
    if r < 1e-14 {
        return (0.0, [0.0; 3]);
    }
    (r, [0.5 * half / r, -0.5 * half / r, x[2] / r])
}

fn barlat(s: &V3, first: &[f64; 5], second: &[f64; 5], a: f64) -> (f64, V3) {
    let (x, y) = (mapped(first, s), mapped(second, s));
    let ((r1, d1), (r2, d2)) = (radius(&x), radius(&y));
    let middle = 0.5 * (y[0] + y[1]);
    // The three differences whose powers are added; the last two are
    // `2 X2 + X1` and `2 X1 + X2` of the second map.
    let t = [2.0 * r1, 3.0 * middle - r2, 3.0 * middle + r2];
    let most = t.iter().fold(0.0f64, |m, v| m.max(v.abs()));
    if most < 1e-12 {
        return (0.0, [0.0; 3]);
    }
    let u = t.map(|v| v / most);
    let half = 0.5 * u.iter().map(|v| v.abs().powf(a)).sum::<f64>();
    let size = most * half.powf(1.0 / a);
    let common = 0.5 * half.powf(1.0 / a - 1.0);
    let g = u.map(|v| common * v.signum() * v.abs().powf(a - 1.0));
    let one = back(first, &d1.map(|d| 2.0 * g[0] * d));
    let even = 1.5 * (g[1] + g[2]);
    let apart = g[2] - g[1];
    let two = [even + apart * d2[0], even + apart * d2[1], apart * d2[2]];
    let two = back(second, &two);
    (size, std::array::from_fn(|k| one[k] + two[k]))
}

/// How far the law with these constants is off each of the eight values.
fn misses(c: &[f64; 8], d: &Directions, exponent: f64) -> [f64; 8] {
    let law = maps(c, exponent);
    let mut out = [0.0; 8];
    for (k, angle) in [0.0f64, 45.0, 90.0].into_iter().enumerate() {
        let (sin, cos) = angle.to_radians().sin_cos();
        let (size, flow) = law.even_stress(&[cos * cos, sin * sin, sin * cos]);
        let across = flow[0] * sin * sin + flow[1] * cos * cos - flow[2] * sin * cos;
        out[2 * k] = size * d.strength[k] - 1.0;
        out[2 * k + 1] = across + d.r[k] * (flow[0] + flow[1]);
    }
    let (size, flow) = law.even_stress(&[1.0, 1.0, 0.0]);
    out[6] = size * d.both[0] - 1.0;
    out[7] = flow[1] - d.both[1] * flow[0];
    out
}

/// The change that would bring all misses to zero if they were straight.
fn newton(c: &[f64; 8], off: &[f64; 8], d: &Directions, exponent: f64) -> Option<[f64; 8]> {
    const STEP: f64 = 1e-7;
    let mut rows = [[0.0; 9]; 8];
    for k in 0..8 {
        let mut moved = *c;
        moved[k] += STEP;
        let there = misses(&moved, d, exponent);
        for i in 0..8 {
            rows[i][k] = (there[i] - off[i]) / STEP;
        }
    }
    for i in 0..8 {
        rows[i][8] = -off[i];
    }
    solve(rows)
}

/// Gauss with the largest pivot of each column.
fn solve(mut m: [[f64; 9]; 8]) -> Option<[f64; 8]> {
    for k in 0..8 {
        let best = (k..8).max_by(|a, b| m[*a][k].abs().total_cmp(&m[*b][k].abs()))?;
        if !(m[best][k].abs() > 1e-12) {
            return None;
        }
        m.swap(k, best);
        let own = m[k];
        for row in m.iter_mut().skip(k + 1) {
            let part = row[k] / own[k];
            for (v, o) in row.iter_mut().zip(own).skip(k) {
                *v -= part * o;
            }
        }
    }
    let mut x = [0.0; 8];
    for k in (0..8).rev() {
        let known: f64 = (k + 1..8).map(|j| m[k][j] * x[j]).sum();
        x[k] = (m[k][8] - known) / m[k][k];
    }
    Some(x)
}
