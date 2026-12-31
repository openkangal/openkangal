// SPDX-License-Identifier: AGPL-3.0-or-later
//! From rest to high frequency without a gap: an impedance known at some
//! frequencies as a resistance in a row with steps of a resistance beside a
//! coil, and one more coil,
//!
//! `Z = R0 + jω L + Σ R_n jω / (jω + p_n)`, `p_n = R_n / L_n`.
//!
//! All parts are 0 or more, so the circuit can never give out energy. The
//! places of the steps are moved until the difference is least; the parts
//! are then the least squares among numbers not below 0, found by trying
//! every choice of those that are 0 (a round wire has just such steps:
//! docs/design/electro.md, "Conductors joined").

use kangal_linsolve::c64;
use std::f64::consts::TAU;

pub const MOST_STEPS: usize = 5;
/// Fewer steps do when they are as near as this.
const NEAR: f64 = 0.01;
const PARTS: usize = MOST_STEPS + 2;

/// A resistance beside a coil.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Step {
    /// ohm.
    pub resistance: f64,
    /// H.
    pub inductance: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ladder {
    /// ohm, at rest.
    pub resistance: f64,
    /// H, at the highest frequency.
    pub inductance: f64,
    pub steps: Vec<Step>,
    /// The largest difference from what was given, as a part.
    pub off: f64,
}

impl Ladder {
    pub fn at(&self, frequency: f64) -> c64 {
        let s = c64::new(0.0, TAU * frequency);
        let mut z = c64::new(self.resistance, 0.0) + s * self.inductance;
        for step in &self.steps {
            let coil = s * step.inductance;
            z += coil * step.resistance / (coil + c64::new(step.resistance, 0.0));
        }
        z
    }

    /// The nearest ladder to the impedances `z` (Hz, ohm); one at 0 Hz is the
    /// resistance at rest. `None` with fewer than two frequencies above 0.
    pub fn fit(z: &[(f64, c64)]) -> Option<Ladder> {
        let known: Vec<(f64, c64)> = (z.iter())
            .filter(|(f, z)| *f >= 0.0 && f.is_finite() && z.norm_sqr() > 0.0)
            .copied()
            .collect();
        let above = || known.iter().map(|k| k.0).filter(|f| *f > 0.0);
        let (least, most) = (
            above().reduce(f64::min)?,
            above().reduce(f64::max).unwrap_or(0.0),
        );
        if !(most > least) {
            return None;
        }
        let ends = [(TAU * least).ln(), (TAU * most).ln()];
        let all = (0..=MOST_STEPS.min(known.len().saturating_sub(1)))
            .filter_map(|n| ladder_of(&known, ends, n));
        let mut best: Option<Ladder> = None;
        for found in all {
            let near = found.off < NEAR;
            if best.as_ref().is_none_or(|b| found.off < b.off) {
                best = Some(found);
            }
            if near {
                break;
            }
        }
        best
    }
}

/// The parts for given places of the steps, and what is left.
struct Parts {
    left: f64,
    parts: [f64; PARTS],
}

fn ladder_of(known: &[(f64, c64)], [low, high]: [f64; 2], count: usize) -> Option<Ladder> {
    let wide = high - low;
    let mut at: Vec<f64> = (0..count)
        .map(|i| low + wide * (i as f64 + 0.5) / count as f64 + 1.0)
        .collect();
    let mut best = parts(known, &at)?;
    let mut by = wide / (2 * count.max(1)) as f64;
    while by > 0.01 && count > 0 {
        let mut moved = false;
        for i in 0..count {
            for way in [by, -by] {
                let before = at[i];
                at[i] = before + way;
                match parts(known, &at) {
                    Some(found) if found.left < best.left * (1.0 - 1e-6) => {
                        best = found;
                        moved = true;
                        break;
                    }
                    _ => at[i] = before,
                }
            }
        }
        if !moved {
            by *= 0.5;
        }
    }
    let steps = (at.iter().zip(&best.parts[2..])).filter(|(_, r)| **r > 0.0);
    let mut out = Ladder {
        resistance: best.parts[0],
        inductance: best.parts[1],
        steps: steps
            .map(|(place, r)| Step {
                resistance: *r,
                inductance: r / place.exp(),
            })
            .collect(),
        off: 0.0,
    };
    let off = |(f, z): &(f64, c64)| ((out.at(*f) - *z).norm_sqr() / z.norm_sqr()).sqrt();
    out.off = known.iter().map(off).fold(0.0, kangal_field::larger);
    Some(out)
}

/// The least squares of the parts, each difference over the size of `Z`.
fn parts(known: &[(f64, c64)], at: &[f64]) -> Option<Parts> {
    let n = at.len() + 2;
    let mut normal = [[0.0; PARTS]; PARTS];
    let mut right = [0.0; PARTS];
    let mut whole = 0.0;
    for (f, z) in known {
        let s = c64::new(0.0, TAU * f);
        let mut row = [c64::new(0.0, 0.0); PARTS];
        row[0] = c64::new(1.0, 0.0);
        row[1] = s;
        for (own, place) in row[2..].iter_mut().zip(at) {
            *own = s / (s + c64::new(place.exp(), 0.0));
        }
        let weight = 1.0 / z.norm_sqr();
        let both = |a: c64, b: c64| weight * (a.re * b.re + a.im * b.im);
        for i in 0..n {
            for j in 0..n {
                normal[i][j] += both(row[i], row[j]);
            }
            right[i] += both(row[i], *z);
        }
        whole += 1.0;
    }
    // Every column to the same size: H and ohm are far apart.
    let size: Vec<f64> = (0..n).map(|i| normal[i][i].sqrt()).collect();
    if size.iter().any(|s| !(*s > 0.0)) {
        return None;
    }
    for i in 0..n {
        for j in 0..n {
            normal[i][j] /= size[i] * size[j];
        }
        right[i] /= size[i];
    }
    let mut best: Option<Parts> = None;
    for choice in 1usize..1 << n {
        let own: Vec<usize> = (0..n).filter(|i| choice >> i & 1 == 1).collect();
        let Some(x) = solved(&normal, &right, &own) else {
            continue;
        };
        if x.iter().any(|x| *x < 0.0) {
            continue;
        }
        let gained: f64 = own.iter().zip(&x).map(|(i, x)| x * right[*i]).sum();
        let left = (whole - gained).max(0.0);
        if best.as_ref().is_none_or(|b| left < b.left) {
            let mut parts = [0.0; PARTS];
            for (i, x) in own.iter().zip(&x) {
                parts[*i] = x / size[*i];
            }
            best = Some(Parts { left, parts });
        }
    }
    best
}

/// The equations of the rows `own`, by Cholesky; `None` when two of them say
/// the same.
fn solved(a: &[[f64; PARTS]; PARTS], b: &[f64; PARTS], own: &[usize]) -> Option<Vec<f64>> {
    let n = own.len();
    let mut l = [[0.0; PARTS]; PARTS];
    for i in 0..n {
        for j in 0..=i {
            let sum: f64 = (0..j).map(|k| l[i][k] * l[j][k]).sum();
            let left = a[own[i]][own[j]] - sum;
            if i == j {
                if left < 1e-12 {
                    return None;
                }
                l[i][i] = left.sqrt();
            } else {
                l[i][j] = left / l[j][j];
            }
        }
    }
    let mut x = vec![0.0; n];
    for i in 0..n {
        let sum: f64 = (0..i).map(|k| l[i][k] * x[k]).sum();
        x[i] = (b[own[i]] - sum) / l[i][i];
    }
    for i in (0..n).rev() {
        let sum: f64 = (i + 1..n).map(|k| l[k][i] * x[k]).sum();
        x[i] = (x[i] - sum) / l[i][i];
    }
    Some(x)
}
