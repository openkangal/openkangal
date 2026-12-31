// SPDX-License-Identifier: AGPL-3.0-or-later
//! The modes at the end of a wave guide or line: fields that keep their
//! shape and go as `exp(-j β z)`. With the field along the port `e` and
//! `E_z = j β ψ` the equations are
//!
//! `∫ 1/μ curl e curl v - k² ε e·v + β² ∫ 1/μ (e + ∇ψ)·v = 0`,
//! `∫ 1/μ (e + ∇ψ)·∇w - k² ε ψ w = 0`,
//!
//! a pencil in `β²` (J. F. Lee, D. K. Sun, Z. J. Cendes, IEEE Trans. Microw.
//! Theory Tech. 39 (1991) 1262). It has false solutions at `β = 0` only;
//! those wanted lie near the largest `β` a material of the port allows, so
//! the pencil is turned inside out about a place just above it.
//!
//! In a port with one material the shapes do not follow the frequency: they
//! are found once, and the rest is by formula.

use super::face::PortFace;
use super::{arnoldi, going, over_impedance, PortMode, Shape};
use crate::model::{Medium, WaveOptions};
use crate::pattern::pattern;
use crate::vector::{NOTHING, ONE};
use crate::{WaveError, Z0};
use faer::{c64, Mat, Side};
use kangal_field::vec3::dot;
use kangal_linsolve::{Analysis, ComplexCsr, Csr};

/// The place the pencil is turned about, over the largest `β²`.
const ABOVE: f64 = 1.05;
/// Below this part of it a solution is one of the false ones.
const FALSE: f64 = 1e-6;
/// Modes whose `β²` differ by less than this part count as equal.
const EQUAL: f64 = 1e-3;
/// Below this part of the square of the wave number a mode has no cut-off.
const LINE: f64 = 1e-4;
/// How the wave number grows until enough modes go through, and how often.
const GROW: f64 = 1.35;
const TIMES: usize = 24;

/// What a mode of a port with one material is, to know it at any frequency.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Family {
    /// Is the magnetic field across the way, and an electric one along it?
    along: bool,
    /// The square of the wave number across, 1/mm².
    across: f64,
    /// `∫ e·e`.
    size: f64,
}

impl Family {
    /// What the mode is at a wave number.
    pub fn set(&self, mode: &mut PortMode, m: &Medium, k: f64) {
        let permittivity = m.permittivity_at(k);
        let beta = going(permittivity * (k * k * m.permeability) - ONE * self.across);
        mode.propagation = Some(beta);
        mode.admittance = match self.along {
            true => permittivity * (k * self.size / Z0) / beta,
            false => over_impedance(beta, k) * (self.size / m.permeability),
        };
        mode.refer = mode.admittance;
    }
}

/// A solution: `β²`, then the field and the potential.
struct Found {
    square: c64,
    x: Vec<c64>,
}

/// The matrices of the pencil `(curls and field) x = β² (tie) x`.
struct Pencil<'a> {
    face: &'a PortFace,
    pattern: Csr,
    left: Vec<c64>,
    tie: Vec<c64>,
}

impl<'a> Pencil<'a> {
    fn new(face: &'a PortFace, k: f64, lossless: bool) -> Pencil<'a> {
        let fields = face.fields.len();
        let count = fields + face.potentials;
        let ids = |t: usize| -> Vec<u32> {
            let t = &face.triangles[t];
            let potentials = t.potentials.iter().flatten().map(|p| fields as u32 + p);
            t.fields
                .iter()
                .flatten()
                .copied()
                .chain(potentials)
                .collect()
        };
        let pattern = pattern(count, face.triangles.len(), ids);
        let mut left = vec![NOTHING; pattern.nnz()];
        let mut tie = vec![NOTHING; pattern.nnz()];
        let mut put = |into_left: bool, r: u32, c: u32, v: c64| {
            let at = pattern.position(r as usize, c as usize);
            let at = at.expect("an entry of the pattern");
            match into_left {
                true => left[at] += v,
                false => tie[at] += v,
            }
        };
        for t in &face.triangles {
            let over = 1.0 / t.medium.permeability;
            let permittivity = match lossless {
                true => ONE * t.medium.permittivity,
                false => t.medium.permittivity_at(k),
            };
            for p in face.points(t) {
                for (i, r) in t.fields.iter().enumerate() {
                    let Some(r) = *r else { continue };
                    for (j, c) in t.fields.iter().enumerate() {
                        let Some(c) = *c else { continue };
                        let mass = p.area * dot(p.field[i], p.field[j]);
                        let turned = p.area * over * p.curl[i] * p.curl[j];
                        put(true, r, c, permittivity * (k * k * mass) - ONE * turned);
                        put(false, r, c, ONE * (over * mass));
                    }
                    for (j, c) in t.potentials.iter().enumerate() {
                        let Some(c) = *c else { continue };
                        let c = c + fields as u32;
                        let v = ONE * (p.area * over * dot(p.field[i], p.slope[j]));
                        put(false, r, c, v);
                        put(false, c, r, v);
                    }
                }
                for (i, r) in t.potentials.iter().enumerate() {
                    let Some(r) = *r else { continue };
                    for (j, c) in t.potentials.iter().enumerate() {
                        let Some(c) = *c else { continue };
                        let stiff = p.area * over * dot(p.slope[i], p.slope[j]);
                        let mass = p.area * k * k * p.potential[i] * p.potential[j];
                        let (r, c) = (r + fields as u32, c + fields as u32);
                        put(false, r, c, ONE * stiff - permittivity * mass);
                    }
                }
            }
        }
        Pencil {
            face,
            pattern,
            left,
            tie,
        }
    }

    fn times(&self, values: &[c64], x: &[c64]) -> Vec<c64> {
        let a = &self.pattern;
        (0..a.nrows)
            .map(|r| {
                let row = a.indptr[r]..a.indptr[r + 1];
                row.map(|at| values[at] * x[a.indices[at] as usize]).sum()
            })
            .collect()
    }

    /// The solutions with the largest `β²`, `wanted` at most, that are no
    /// false ones.
    fn solve(&self, about: f64, wanted: usize, o: &WaveOptions) -> Result<Vec<Found>, WaveError> {
        let shifted = self.left.iter().zip(&self.tie);
        let a = ComplexCsr {
            pattern: &self.pattern,
            values: shifted.map(|(l, t)| *l - *t * about).collect(),
        };
        let factor = Analysis::of(&self.pattern)?.factor_complex(&a, o.stopped)?;
        let operate = |x: &[c64]| -> Result<Vec<c64>, WaveError> {
            let b = self.times(&self.tie, x);
            Ok(factor.solve_checked(&a, &b, 1e-10)?)
        };
        let pairs = arnoldi::largest(self.pattern.nrows, wanted, &operate, o.stopped)?;
        let mut out: Vec<Found> = pairs
            .into_iter()
            .map(|(v, x)| Found {
                square: ONE * about + ONE / v,
                x,
            })
            .filter(|f| f.square.re > FALSE * about)
            .collect();
        out.sort_by(|a, b| b.square.re.total_cmp(&a.square.re));
        Ok(out)
    }

    /// `∫ 1/μ a·b` of the fields along the port, and `∫ 1/μ a·(b + ∇ψ)`.
    fn products(&self, a: &[c64], b: &[c64]) -> [c64; 2] {
        let fields = self.face.fields.len();
        let mut alone = b.to_vec();
        alone[fields..].iter_mut().for_each(|v| *v = NOTHING);
        let of = |b: &[c64]| -> c64 {
            let y = self.times(&self.tie, b);
            a[..fields].iter().zip(&y).map(|(a, y)| *a * *y).sum()
        };
        [of(&alone), of(b)]
    }
}

/// The shapes among equal modes are not single: any mixture is one too, also
/// one that turns. Gives as many real ones that have nothing in common, in
/// the field along the port and in what they carry.
fn parted(p: &Pencil, group: &[Found]) -> Vec<Vec<c64>> {
    let mut real: Vec<Vec<c64>> = Vec::new();
    for f in group {
        real.push(f.x.iter().map(|v| ONE * v.re).collect());
        real.push(f.x.iter().map(|v| ONE * v.im).collect());
    }
    // The largest first, the others without what is in it.
    let mut kept: Vec<Vec<c64>> = Vec::new();
    while kept.len() < group.len() {
        let sizes: Vec<f64> = real.iter().map(|x| p.products(x, x)[0].re).collect();
        let Some(best) = (0..real.len()).max_by(|a, b| sizes[*a].total_cmp(&sizes[*b])) else {
            break;
        };
        let size = sizes[best];
        if !(size > 0.0) {
            break;
        }
        let own = real.swap_remove(best);
        for x in &mut real {
            let part = p.products(&own, x)[0] / size;
            x.iter_mut().zip(&own).for_each(|(x, o)| *x -= part * *o);
        }
        kept.push(own.iter().map(|v| *v / size.sqrt()).collect());
    }
    let n = kept.len();
    if n < 2 {
        return kept;
    }
    let carried = |i: usize, j: usize| p.products(&kept[i], &kept[j])[1].re;
    let m = Mat::from_fn(n, n, |i, j| 0.5 * (carried(i, j) + carried(j, i)));
    let Ok(e) = m.self_adjoint_eigen(Side::Lower) else {
        return kept;
    };
    (0..n)
        .map(|c| {
            let mut x = vec![NOTHING; kept[0].len()];
            for (i, own) in kept.iter().enumerate() {
                let by = e.U()[(i, c)];
                x.iter_mut().zip(own).for_each(|(x, o)| *x += *o * by);
            }
            x
        })
        .collect()
}

/// The strength and sign a shape is given in: 1 V for one of a line where
/// there are two conductors, else `∫ 1/μ e·e = 1`. Says whether it has a
/// voltage.
fn scaled(p: &Pencil, mut x: Vec<c64>, of_line: bool) -> (Vec<c64>, bool) {
    let fields = p.face.fields.len();
    let size = p.products(&x, &x)[0].sqrt();
    let voltage = p.face.voltage(&x[..fields]).filter(|_| of_line);
    let line = voltage.filter(|v| v.norm() > 1e-6 * size.norm());
    let by = match line {
        Some(v) => v,
        None => {
            let turned = (p.face.leaning(&x[..fields]) / size).re < 0.0;
            if turned {
                -size
            } else {
                size
            }
        }
    };
    x.iter_mut().for_each(|x| *x = *x / by);
    (x, line.is_some())
}

/// At the wave number `k`.
fn largest_index(face: &PortFace, k: f64) -> f64 {
    let of = |m: &Medium| match m.spread {
        Some(_) => (m.permittivity_at(k).re * m.permeability).sqrt(),
        None => m.index(),
    };
    let all = face.triangles.iter().map(|t| of(&t.medium));
    all.fold(0.0, kangal_field::larger)
}

fn shape_of(face: &PortFace, x: &[c64], mode: PortMode) -> Shape {
    let field = face.fields.iter().zip(x).map(|(f, v)| (f.0, *v));
    Shape {
        field: field.collect(),
        mode,
    }
}

/// The modes that go through at `k`, `wanted` at most: found for this one
/// wave number.
pub(super) fn modes(
    face: &PortFace,
    port: usize,
    wanted: usize,
    k: f64,
    options: &WaveOptions,
) -> Result<Vec<Shape>, WaveError> {
    let pencil = Pencil::new(face, k, false);
    let about = ABOVE * (k * largest_index(face, k)).powi(2);
    let found = pencil.solve(about, wanted, options)?;
    let shapes = found.into_iter().enumerate().map(|(number, f)| {
        let (x, is_line) = scaled(&pencil, f.x, number == 0);
        let beta = going(f.square);
        let admittance = over_impedance(beta, k) * pencil.products(&x, &x)[1];
        let mode = PortMode {
            port,
            number,
            propagation: Some(beta),
            cut_off: None,
            admittance,
            refer: admittance,
            is_line,
        };
        shape_of(face, &x, mode)
    });
    Ok(shapes.collect())
}

/// The first modes of a port with one material, for all wave numbers.
pub(super) fn fixed(
    face: &PortFace,
    port: usize,
    wanted: usize,
    options: &WaveOptions,
) -> Result<Vec<(Shape, Option<Family>)>, WaveError> {
    let Some(medium) = face.filling else {
        return Ok(Vec::new());
    };
    let index = medium.index();
    // One more, so that equal ones at the end are seen together.
    let asked = wanted + 1;
    let mut k = 0.5 * std::f64::consts::PI / (face.size * index);
    let (mut pencil, mut found) = (Pencil::new(face, k, true), Vec::new());
    for _ in 0..TIMES {
        pencil = Pencil::new(face, k, true);
        let about = ABOVE * (k * index).powi(2);
        found = pencil.solve(about, asked + 1, options)?;
        if found.len() >= asked || face.fields.len() <= asked {
            break;
        }
        k *= GROW;
    }
    let whole = (k * index).powi(2);
    let mut out = Vec::new();
    let mut rest = &found[..];
    while let Some(first) = rest.first() {
        let near = |f: &&Found| (first.square - f.square).norm() < EQUAL * whole;
        let count = rest.iter().take_while(near).count();
        let (group, after) = rest.split_at(count);
        rest = after;
        let square = group.iter().map(|f| f.square.re).sum::<f64>() / count as f64;
        for x in parted(&pencil, group) {
            if out.len() == wanted {
                break;
            }
            let across = whole - square;
            let is_line = across < LINE * whole;
            let (x, has_voltage) = scaled(&pencil, x, is_line);
            let [own, carried] = pencil.products(&x, &x).map(|v| v.re);
            // `∫ e·(e + ∇ψ)` over `∫ e·e` is 1, or `k²εμ / β²`.
            let along = !is_line && carried / own - 1.0 > 0.5 * (whole / square - 1.0);
            let family = Family {
                along,
                across: if is_line { 0.0 } else { across },
                size: own * medium.permeability,
            };
            let mut mode = PortMode {
                port,
                number: out.len(),
                propagation: None,
                cut_off: Some(family.across.max(0.0).sqrt() / index),
                admittance: ONE,
                refer: ONE,
                is_line: has_voltage,
            };
            family.set(&mut mode, &medium, k);
            out.push((shape_of(face, &x, mode), Some(family)));
        }
    }
    Ok(out)
}
