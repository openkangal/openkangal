// SPDX-License-Identifier: AGPL-3.0-or-later
//! Many of the same antenna in rows and columns, driven one after the other
//! in phase so that they send into one direction (C. A. Balanis, Antenna
//! Theory, chapter 6). What neighbours do to each other is left out.
//! Design: `docs/design/waves.md`, "Rows of antennas".

use super::{directions, FarField, Pattern};
use kangal_field::vec3::{self, V3};
use std::f64::consts::{PI, TAU};

/// How strongly the ones towards the ends are driven.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Taper {
    Even,
    /// All side lobes so many dB below the beam (C. L. Dolph, Proc. IRE 34,
    /// 1946).
    EqualLobes(f64),
}

/// So many along one axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row {
    /// 0 to 2: along X, Y or Z.
    pub axis: usize,
    pub count: usize,
    /// mm.
    pub apart: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lattice {
    pub rows: [Row; 2],
    /// The direction the beam is steered into: from Z, and from X.
    pub towards: [f64; 2],
    pub taper: Taper,
}

/// The beam in the plane of a row and the strongest direction.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RowBeam {
    /// rad between the directions of half the power.
    pub width: Option<f64>,
    /// The highest side lobe over the beam, a part.
    pub lobe: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ArrayPattern {
    pub directivity: f64,
    /// `theta`, `phi`.
    pub strongest: [f64; 2],
    pub beams: [Option<RowBeam>; 2],
    /// Another beam as strong comes up when they stand too far apart.
    pub repeats: bool,
}

/// The drives of `count` in a row, the strongest 1.
pub fn drives(count: usize, taper: Taper) -> Vec<f64> {
    let Taper::EqualLobes(below) = taper else {
        return vec![1.0; count];
    };
    if count < 3 {
        return vec![1.0; count];
    }
    // The polynomial of Chebyshev of one degree less, over the angle from
    // one to the next, taken apart into its waves.
    let degree = (count - 1) as f64;
    let high = 10f64.powf(below.abs() / 20.0);
    let widest = (high.acosh() / degree).cosh();
    let value = |x: f64| match x.abs() <= 1.0 {
        true => (degree * x.acos()).cos(),
        false => {
            let sign = if x < 0.0 && count % 2 == 0 { -1.0 } else { 1.0 };
            sign * (degree * x.abs().acosh()).cosh()
        }
    };
    let n = count as f64;
    let middle = 0.5 * degree;
    let mut out: Vec<f64> = (0..count)
        .map(|k| {
            let at = |p: usize| {
                let half = PI * p as f64 / n;
                value(widest * half.cos()) * (2.0 * half * (k as f64 - middle)).cos()
            };
            (0..count).map(at).sum::<f64>()
        })
        .collect();
    let most = out.iter().copied().fold(0.0, kangal_field::larger);
    out.iter_mut().for_each(|w| *w /= most);
    out
}

/// The lattice with its drives, for one wave number.
struct Driven<'a> {
    lattice: &'a Lattice,
    drives: [Vec<f64>; 2],
    k: f64,
    towards: V3,
}

impl Driven<'_> {
    fn of(lattice: &Lattice, k: f64) -> Driven<'_> {
        Driven {
            drives: lattice.rows.map(|r| drives(r.count, lattice.taper)),
            towards: directions(lattice.towards[0], lattice.towards[1])[0],
            lattice,
            k,
        }
    }

    /// How many times the power of one goes this way.
    fn factor(&self, ray: V3) -> f64 {
        let of_row = |(row, drives): (&Row, &Vec<f64>)| {
            let step = self.k * row.apart * (ray[row.axis] - self.towards[row.axis]);
            let (mut re, mut im) = (0.0, 0.0);
            for (n, w) in drives.iter().enumerate() {
                let (sin, cos) = (step * n as f64).sin_cos();
                re += w * cos;
                im += w * sin;
            }
            re * re + im * im
        };
        let all = self.lattice.rows.iter().zip(&self.drives);
        all.map(of_row).product()
    }

    /// Does a second beam appear? At the edge of what can be seen in the
    /// plane of a row.
    fn repeats(&self) -> bool {
        let row = |r: &Row| {
            let own = self.towards[r.axis].abs();
            r.count > 1 && r.apart / (TAU / self.k) * (1.0 + own) >= 1.0
        };
        self.lattice.rows.iter().any(row)
    }
}

/// How much more a row sends into `ray` than one antenna driven as its
/// strongest.
pub fn array_factor(lattice: &Lattice, wave_number: f64, ray: V3) -> f64 {
    Driven::of(lattice, wave_number).factor(ray)
}

/// `one`: the pattern of a single antenna.
pub fn array_pattern(far: &FarField, one: &Pattern, lattice: &Lattice) -> ArrayPattern {
    let own = Driven::of(lattice, far.wave_number);
    // Eight steps in the narrowest beam.
    let longest = (lattice.rows.iter())
        .map(|r| r.count as f64 * r.apart)
        .fold(0.0, kangal_field::larger);
    let rows = one.theta.len() - 1;
    let wanted = 8.0 * PI * longest * far.wave_number / TAU;
    let finer = ((wanted / rows as f64).ceil() as usize).clamp(1, 12);
    let steps = rows * finer;
    let around = 2 * steps;
    let step = PI / steps as f64;
    let columns = one.phi.len();
    // The antenna alone changes slowly: between its directions in a line.
    let single = |i: usize, j: usize| {
        let (a, b) = (i / finer, j / finer);
        let (s, t) = (
            (i % finer) as f64 / finer as f64,
            (j % finer) as f64 / finer as f64,
        );
        let at = |a: usize, b: usize| one.intensity[a.min(rows) * columns + b % columns];
        (1.0 - s) * ((1.0 - t) * at(a, b) + t * at(a, b + 1))
            + s * ((1.0 - t) * at(a + 1, b) + t * at(a + 1, b + 1))
    };
    let (mut power, mut strongest, mut peak) = (0.0, 0.0, lattice.towards);
    for i in 0..=steps {
        let theta = step * i as f64;
        let from = (theta - 0.5 * step).max(0.0);
        let to = (theta + 0.5 * step).min(PI);
        let area = (from.cos() - to.cos()) * TAU / around as f64;
        for j in 0..around {
            let phi = TAU * j as f64 / around as f64;
            let ray = directions(theta, phi)[0];
            let halved = far.mirrors.iter().filter(|m| ray[m.axis].abs() < 1e-9);
            let u = single(i, j) * own.factor(ray);
            power += u * area * 0.5f64.powi(halved.count() as i32);
            if u > strongest {
                (strongest, peak) = (u, [theta, phi]);
            }
        }
    }
    let at = |ray: V3| far.intensity(ray) * own.factor(ray);
    let top = directions(peak[0], peak[1])[0];
    let mut reach = step;
    let mut best = at(top);
    while reach > 1e-3 * step {
        let across = reach / peak[0].sin().abs().max(0.05);
        let near = [[-reach, 0.0], [reach, 0.0], [0.0, -across], [0.0, across]];
        let found = near
            .map(|d| [(peak[0] + d[0]).clamp(0.0, PI), peak[1] + d[1]])
            .map(|p| (at(directions(p[0], p[1])[0]), p))
            .into_iter()
            .reduce(|a, b| if b.0 > a.0 { b } else { a });
        match found {
            Some((u, p)) if u > best * (1.0 + 1e-12) => (best, peak) = (u, p),
            _ => reach *= 0.5,
        }
    }
    peak[1] = peak[1].rem_euclid(TAU);
    let top = directions(peak[0], peak[1])[0];
    let beams = lattice.rows.map(|r| {
        (r.count > 1).then(|| {
            let fine = step.min(0.05 / (r.count as f64 * r.apart * far.wave_number / TAU).max(1.0));
            beam(&at, top, r.axis, fine)
        })
    });
    ArrayPattern {
        directivity: 4.0 * PI * best / power,
        strongest: peak,
        beams,
        repeats: own.repeats(),
    }
}

/// Along the great circle through `top` and `axis`, in steps of `step`.
fn beam(at: &impl Fn(V3) -> f64, top: V3, axis: usize, step: f64) -> RowBeam {
    let mut along = [0.0; 3];
    along[axis] = 1.0;
    let own = top[axis];
    vec3::add(&mut along, -own, top);
    let length = vec3::norm(along);
    if length < 1e-6 {
        // The beam goes along the row itself: every plane is alike.
        return RowBeam::default();
    }
    let on = |angle: f64| {
        let (sin, cos) = angle.sin_cos();
        let mut ray = [0.0; 3];
        vec3::add(&mut ray, cos, top);
        vec3::add(&mut ray, sin / length, along);
        at(ray)
    };
    let most = on(0.0);
    let count = (0.5 * PI / step) as usize;
    let side = |way: f64| -> (Option<f64>, f64) {
        let mut before = most;
        let (mut half, mut fallen, mut lobe) = (None, false, 0.0f64);
        for i in 1..=count {
            let angle = way * step * i as f64;
            let u = on(angle);
            if half.is_none() && u < 0.5 * most {
                let part = (before - 0.5 * most) / (before - u);
                half = Some(step * (i as f64 - 1.0 + part));
            }
            fallen |= half.is_some() && u > before;
            if fallen {
                lobe = lobe.max(u);
            }
            before = u;
        }
        (half, lobe)
    };
    let ((a, first), (b, second)) = (side(1.0), side(-1.0));
    let lobe = first.max(second);
    RowBeam {
        width: a.zip(b).map(|(a, b)| a + b),
        lobe: (lobe > 0.0).then_some(lobe / most),
    }
}

#[cfg(test)]
#[path = "array_tests.rs"]
mod tests;
