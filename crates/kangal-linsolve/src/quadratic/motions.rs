// SPDX-License-Identifier: AGPL-3.0-or-later
//! The motions `x exp(l t)` of equations with damping, nearest to a point `s`
//! of the plane of `l`: Arnoldi's method on
//! `S = (A - s B)⁻¹ B`, where `A z = l B z` is the equation written for
//! `z = (x, l x)`. One application of `S` takes one solution of `Q(s)`
//! (F. Tisseur, K. Meerbergen, SIAM Review 43, 2001, 235). The basis is
//! restarted from the best part of its Schur form (G. W. Stewart, SIAM J.
//! Matrix Anal. Appl. 23, 2001, 601).

use super::{length, product, Equations, Shifted};
use crate::schur::Schur;
use crate::SolveError;
use faer::c64;

/// Unknowns up to which the basis takes in the whole space.
const SMALL: usize = 60;
const RESTARTS: usize = 100;
/// What is left of a pair in the basis, beside its value.
const SETTLED: f64 = 1e-12;
/// What may be left of the equation for a motion that is told.
const GOOD: f64 = 1e-10;
/// A vector that shrinks by this much lies in the space already.
const CLOSED: f64 = 1e-14;
/// Of a solution with the factor.
const SOLVED: f64 = 1e-13;
/// Motions closer than this are one.
const TWINS: f64 = 1e-8;
/// Growth or swinging below this part of the value is none.
const NOTHING: f64 = 1e-6;
/// Motions asked for in one circle, and circles at most.
const CIRCLE: usize = 12;
const CIRCLES: usize = 40;

/// A motion that dies out or grows: `x exp(l t)`.
#[derive(Clone, Debug)]
pub struct DampedMotion {
    /// Growth (1/s) and speed of the swing (rad/s).
    pub l: c64,
    /// Of length 1.
    pub shape: Vec<c64>,
    /// `y` with `yᴴ Q(l) = 0` and `yᴴ (2 l M + C) x = 1`; empty where two
    /// motions are about to become one and there is no such length.
    pub left: Vec<c64>,
    /// What is left of the equation, relative.
    pub remainder: f64,
    /// Small changes of the numbers move it far.
    pub sensitive: bool,
}

impl DampedMotion {
    /// Does it swing at all?
    pub fn swings(&self) -> bool {
        self.l.im.abs() > NOTHING * self.l.norm()
    }

    pub fn grows(&self) -> bool {
        self.l.re > NOTHING * self.l.norm()
    }

    /// The share of the critical damping.
    pub fn ratio(&self) -> f64 {
        -self.l.re / self.l.norm()
    }
}

/// The operator `S`, or that of the left vectors, in the scale `g` of `l`
/// (H.-Y. Fan, W.-W. Lin, P. Van Dooren, SIAM J. Matrix Anal. Appl. 26, 2004,
/// 252).
struct Operator<'a> {
    equations: &'a Equations<'a>,
    shifted: &'a Shifted<'a>,
    /// The point over the scale.
    near: c64,
    scale: f64,
    across: bool,
}

impl Operator<'_> {
    fn apply(&self, z: &[c64]) -> Result<Vec<c64>, SolveError> {
        let n = self.equations.size();
        let (x, v) = z.split_at(n);
        let (s, g) = (self.near, self.scale);
        let zero = c64::default();
        let mut b = self
            .equations
            .times([zero, c64::new(g, 0.0), zero], x, self.across);
        let moved: Vec<c64> = x.iter().zip(v).map(|(x, v)| s * *x + *v).collect();
        let m = [c64::new(g * g, 0.0), zero, zero];
        for (b, more) in b
            .iter_mut()
            .zip(self.equations.times(m, &moved, self.across))
        {
            *b = -(*b + more);
        }
        let mut out = self.shifted.solve(&b, self.across, SOLVED)?;
        let second: Vec<c64> = x.iter().zip(&out).map(|(x, w)| *x + s * *w).collect();
        out.extend(second);
        Ok(out)
    }
}

/// Random numbers, the same in every run.
struct Random(u64);

impl Random {
    fn vector(&mut self, size: usize) -> Vec<c64> {
        let mut next = || {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 11) as f64 / (1u64 << 53) as f64 - 0.5
        };
        (0..size).map(|_| c64::new(next(), next())).collect()
    }
}

/// Takes the parts along `basis`, whose vectors have length 1 and are square
/// to each other, out of `w`: twice, so that nothing found comes back.
/// Returns the parts and the length that is left.
fn take_out(basis: &[Vec<c64>], w: &mut [c64]) -> (Vec<c64>, f64) {
    let mut parts = vec![c64::default(); basis.len()];
    for _ in 0..2 {
        for (part, v) in parts.iter_mut().zip(basis) {
            let own = product(v, w);
            *part += own;
            w.iter_mut().zip(v).for_each(|(w, v)| *w -= own * *v);
        }
    }
    (parts, length(w))
}

/// A direction in which `S` only stretches: the value and the vector.
type Stretched = (c64, Vec<c64>);

/// The `wanted` largest values of the operator, with `width` vectors in the
/// basis. Those that did not settle are among them.
fn stretched(
    of: &Operator,
    wanted: usize,
    width: usize,
    stopped: &dyn Fn() -> bool,
) -> Result<(Vec<Stretched>, bool), SolveError> {
    let size = 2 * of.equations.size();
    let width = width.min(size);
    let wanted = wanted.min(width);
    let mut random = Random(0x9E37_79B9_7F4A_7C15);
    // What `S` does to the vectors, by its parts along them.
    let mut h = vec![vec![c64::default(); width]; width];
    let start = |random: &mut Random, basis: &[Vec<c64>]| -> Result<Option<Vec<c64>>, SolveError> {
        // What the operator makes of a random vector has none of what it
        // takes to nothing.
        let mut v = of.apply(&random.vector(size))?;
        let whole = length(&v);
        let (_, left) = take_out(basis, &mut v);
        let some = left > CLOSED * whole && whole > 0.0;
        v.iter_mut().for_each(|x| *x *= 1.0 / left);
        Ok(some.then_some(v))
    };
    let Some(first) = start(&mut random, &[])? else {
        return Ok((Vec::new(), true));
    };
    let mut basis = vec![first];
    // Of the last vector the parts along the basis that was kept.
    let mut tail: Vec<c64> = Vec::new();
    for turn in 0..=RESTARTS {
        let mut after = 0.0;
        let mut whole = false;
        while !whole {
            if stopped() {
                return Err(SolveError::Stopped);
            }
            let j = basis.len() - 1;
            let mut w = of.apply(&basis[j])?;
            let before = length(&w);
            let (parts, left) = take_out(&basis, &mut w);
            for (i, p) in parts.iter().enumerate() {
                h[j][i] = *p;
            }
            // The row the last restart left.
            if !tail.is_empty() {
                for (i, t) in tail.drain(..).enumerate() {
                    h[i][j] = t;
                }
            }
            if left > CLOSED * before {
                w.iter_mut().for_each(|x| *x *= 1.0 / left);
                after = left;
                whole = basis.len() == width;
                if !whole {
                    h[j][j + 1] = c64::new(left, 0.0);
                }
                basis.push(w);
            } else {
                // Closed: what is in it is exact.
                after = 0.0;
                match (basis.len() < width).then(|| start(&mut random, &basis)) {
                    Some(more) => match more? {
                        Some(v) => basis.push(v),
                        None => whole = true,
                    },
                    None => whole = true,
                }
            }
        }
        let count = if after > 0.0 {
            basis.len() - 1
        } else {
            basis.len()
        };
        let flat = (0..count).flat_map(|j| h[j][..count].iter().copied());
        let mut schur = Schur::of(flat.collect(), count)?;
        schur.sort(|v| v.norm());
        let last = |k: usize| schur.turned(count - 1, k) * after;
        let kept = wanted.min(count);
        let vectors: Vec<Vec<c64>> = (0..kept).map(|k| schur.vector(k)).collect();
        let settled = vectors.iter().enumerate().all(|(k, y)| {
            let each = y.iter().enumerate();
            let left = each.fold(c64::default(), |s, (i, y)| s + last(i) * *y);
            left.norm() <= SETTLED * schur.value(k).norm()
        });
        // The vector `Z y` of the basis.
        let made = |y: &dyn Fn(usize) -> c64| -> Vec<c64> {
            let mut out = vec![c64::default(); size];
            for (i, v) in basis.iter().enumerate().take(count) {
                let by = (0..count).fold(c64::default(), |s, k| s + schur.turned(i, k) * y(k));
                out.iter_mut().zip(v).for_each(|(o, v)| *o += by * *v);
            }
            out
        };
        if settled || after == 0.0 || turn == RESTARTS {
            let own = vectors.iter().enumerate();
            let own = own.map(|(k, y)| (schur.value(k), made(&|i| y[i])));
            return Ok((own.collect(), settled || after == 0.0));
        }
        let keep = (wanted + (count - wanted) / 2).clamp(1, count - 1);
        let one = |k: usize| move |i: usize| c64::new(f64::from(u8::from(i == k)), 0.0);
        let mut fresh: Vec<Vec<c64>> = (0..keep).map(|k| made(&one(k))).collect();
        tail = (0..keep).map(last).collect();
        for (j, column) in h.iter_mut().enumerate() {
            for (i, v) in column.iter_mut().enumerate() {
                *v = match i < keep && j < keep {
                    true => schur.triangle(i, j),
                    false => c64::default(),
                };
            }
        }
        fresh.extend(basis.pop());
        basis = fresh;
    }
    Err(SolveError::NoConvergence(1.0))
}

/// The `count` motions whose `l` is nearest to `near`, the nearest first;
/// fewer where there are no more, and without those that did not settle.
/// `near` must not lie on a motion itself; it is moved a little when it does.
/// `NoConvergence` when nothing at all settled.
pub fn motions(
    equations: &Equations,
    near: c64,
    count: usize,
    stopped: &dyn Fn() -> bool,
) -> Result<Vec<DampedMotion>, SolveError> {
    if count == 0 || equations.size() == 0 {
        return Ok(Vec::new());
    }
    let [m, c, k] = equations.sizes;
    if !(m > 0.0 && k > 0.0 && (m + c + k).is_finite()) {
        return Err(SolveError::Shape);
    }
    let scale = (k / m).sqrt();
    let aside = |s: c64| s + c64::new(1e-3 * s.norm().max(1e-3 * scale), 0.0);
    let mut near = near;
    let shifted = match equations.at(near, stopped) {
        Err(
            SolveError::NoConvergence(_)
            | SolveError::BadDiagonal
            | SolveError::NotPositiveDefinite,
        ) => {
            near = aside(near);
            equations.at(near, stopped)?
        }
        done => done?,
    };
    let shifted = match probe(equations, &shifted) {
        true => shifted,
        false => {
            near = aside(near);
            equations.at(near, stopped)?
        }
    };
    let operator = |across: bool| Operator {
        equations,
        shifted: &shifted,
        near: at(near, across) * (1.0 / scale),
        scale,
        across,
    };
    let right = found(&operator(false), count, stopped)?;
    let mut out = Vec::with_capacity(right.len());
    let mut least = f64::INFINITY;
    for (l, x) in right {
        let (l, shape, remainder) = refined(equations, l, x, stopped)?;
        least = least.min(remainder);
        if remainder <= GOOD {
            out.push(DampedMotion {
                l,
                shape,
                left: Vec::new(),
                remainder,
                sensitive: false,
            });
        }
    }
    if out.is_empty() && least.is_finite() {
        return Err(SolveError::NoConvergence(least));
    }
    let lefts = match equations.is_symmetric() || out.is_empty() {
        true => Vec::new(),
        false => found(&operator(true), count + 2, stopped)?,
    };
    for own in &mut out {
        let y = match equations.is_symmetric() {
            true => Some(own.shape.iter().map(|v| v.conj()).collect()),
            false => {
                let away = |l: &c64| (l.conj() - own.l).norm();
                let nearest = lefts
                    .iter()
                    .min_by(|a, b| away(&a.0).total_cmp(&away(&b.0)));
                let nearest =
                    nearest.filter(|n| away(&n.0) <= 1e-6 * own.l.norm().max(1e-6 * scale));
                nearest.map(|n| n.1.clone())
            }
        };
        if let Some(y) = y {
            measure(equations, own, y);
        }
    }
    Ok(out)
}

/// Can `Q(s)` be solved well?
fn probe(equations: &Equations, shifted: &Shifted) -> bool {
    let b = Random(0x2545_F491_4F6C_DD1D).vector(equations.size());
    shifted.solve(&b, false, SOLVED).is_ok()
}

/// The values `l` nearest to the point with their vectors `x`, of length 1.
fn found(
    of: &Operator,
    count: usize,
    stopped: &dyn Fn() -> bool,
) -> Result<Vec<Stretched>, SolveError> {
    let size = 2 * of.equations.size();
    let mut width = match size <= 2 * SMALL {
        true => size,
        false => (2 * count + 10).max(20).min(size - 1),
    };
    let (mut all, settled) = stretched(of, count, width, stopped)?;
    if !settled && 2 * width < size {
        width *= 2;
        all = stretched(of, count, width, stopped)?.0;
    }
    let largest = all.iter().map(|a| a.0.norm()).fold(0.0, f64::max);
    // Nothing: a motion without end, from a mass that is not there.
    all.retain(|a| a.0.norm() > 1e-12 * largest);
    let n = of.equations.size();
    let mut out = Vec::with_capacity(all.len());
    for (theta, z) in all {
        let own = of.near + c64::new(1.0, 0.0) / theta;
        let l = own * of.scale;
        // The vector stands in it twice, the second time `l` as large.
        let (first, second) = z.split_at(n);
        let of_adjoint = |x: &[c64]| {
            let own = length(&of.equations.value(at(l, of.across), x, of.across));
            own / length(x).max(f64::MIN_POSITIVE)
        };
        let better = match of_adjoint(first) <= of_adjoint(second) {
            true => first,
            false => second,
        };
        let long = length(better);
        out.push((l, better.iter().map(|v| *v * (1.0 / long)).collect()));
    }
    Ok(out)
}

/// `value` takes the `l` of `Q(l)`; a left vector was found with its
/// conjugate.
fn at(l: c64, across: bool) -> c64 {
    if across {
        l.conj()
    } else {
        l
    }
}

/// Makes a motion better when it is not good yet: one solution beside its
/// own `l`.
fn refined(
    equations: &Equations,
    mut l: c64,
    mut x: Vec<c64>,
    stopped: &dyn Fn() -> bool,
) -> Result<(c64, Vec<c64>, f64), SolveError> {
    let mut remainder = equations.remainder(l, &x);
    for _ in 0..2 {
        if remainder <= GOOD {
            break;
        }
        let Ok(beside) = equations.at(l * (1.0 + 1e-8), stopped) else {
            break;
        };
        let Ok(mut next) = beside.solve(&x, false, 1e-6) else {
            break;
        };
        let long = length(&next);
        next.iter_mut().for_each(|v| *v *= 1.0 / long);
        let y: Vec<c64> = match equations.is_symmetric() {
            true => next.iter().map(|v| v.conj()).collect(),
            false => next.clone(),
        };
        let slope = equations.times(change(l), &next, false);
        let step = product(&y, &equations.value(l, &next, false)) / product(&y, &slope);
        let moved = if step.is_finite() { l - step } else { l };
        let left = equations.remainder(moved, &next);
        if !(left < remainder) {
            break;
        }
        (l, x, remainder) = (moved, next, left);
    }
    Ok((l, x, remainder))
}

/// The factors of `Q'(l) = 2 l M + C`.
fn change(l: c64) -> [c64; 3] {
    [l * 2.0, c64::new(1.0, 0.0), c64::default()]
}

/// Gives `own` its left vector `y` with the right length, and says whether
/// small changes move it far.
fn measure(equations: &Equations, own: &mut DampedMotion, mut y: Vec<c64>) {
    let along = product(&y, &equations.times(change(own.l), &own.shape, false));
    let ([m, c, _], size) = (equations.sizes, own.l.norm());
    let sizes = length(&y) * length(&own.shape);
    if !(along.norm() > 1e-8 * (2.0 * size * m + c) * sizes) {
        own.sensitive = true;
        return;
    }
    let by = c64::new(1.0, 0.0) / along.conj();
    y.iter_mut().for_each(|v| *v *= by);
    let far = length(&y) * equations.whole(own.l) / size.max(f64::MIN_POSITIVE);
    own.sensitive = far > 1e8;
    own.left = y;
}

/// All motions that swing with `from` to `to` rad/s and those found beside
/// them, at most `most`: circles along the axis of the swings, each reaching
/// into the one before. `false`: there may be more.
pub fn motions_between(
    equations: &Equations,
    [from, to]: [f64; 2],
    most: usize,
    stopped: &dyn Fn() -> bool,
) -> Result<(Vec<DampedMotion>, bool), SolveError> {
    let mut out: Vec<DampedMotion> = Vec::new();
    let mut centre = from.max(1e-3 * to);
    let mut covered = centre;
    for circle in 0..CIRCLES {
        let near = c64::new(0.0, centre);
        let own = match motions(equations, near, CIRCLE, stopped) {
            Err(SolveError::NoConvergence(_)) if circle > 0 => return Ok((out, false)),
            own => own?,
        };
        let radius = own.iter().map(|m| (m.l - near).norm()).fold(0.0, f64::max);
        let all = 2 * equations.size() <= CIRCLE;
        // Two in one circle may truly share their value; one from an earlier
        // circle is the same again.
        let before = out.len();
        for m in own {
            let same = |o: &DampedMotion| (o.l - m.l).norm() <= TWINS * m.l.norm();
            if !out[..before].iter().any(same) {
                out.push(m);
            }
        }
        if all {
            return Ok((out, true));
        }
        if !(radius > 0.0) {
            return Ok((out, false));
        }
        if near.im - radius > covered {
            // A gap to the circle before: one more between them.
            centre = 0.5 * (covered + near.im);
            continue;
        }
        covered = covered.max(near.im + radius);
        if covered >= to {
            return Ok((out, true));
        }
        let inside = out.iter().filter(|m| m.l.im > 0.0).count();
        if inside >= most {
            return Ok((out, false));
        }
        centre = covered + 0.5 * radius;
    }
    Ok((out, false))
}

/// The motions as a person reads them: of each pair the one that swings
/// forwards; what grows first, then by the speed of the swing, and those
/// that do not swing last, the slowest to die first. `pairs`: all numbers of
/// the equations are real; else what does not swing forwards belongs to
/// nothing and is left out.
pub fn told(all: Vec<DampedMotion>, pairs: bool) -> Vec<DampedMotion> {
    let mut out: Vec<DampedMotion> = Vec::new();
    for mut m in all {
        if m.swings() && m.l.im < 0.0 {
            if !pairs {
                continue;
            }
            // Its partner is a motion too, found or not.
            m.l = m.l.conj();
            for v in m.shape.iter_mut().chain(&mut m.left) {
                *v = v.conj();
            }
        } else if !m.swings() && !pairs {
            continue;
        }
        let same = |o: &DampedMotion| (o.l - m.l).norm() <= TWINS * m.l.norm();
        // Several motions may share one `l`; only a pair brought together
        // here is the same one twice.
        if !(pairs
            && out
                .iter()
                .any(|o| same(o) && product(&o.shape, &m.shape).norm() > 0.999))
        {
            out.push(m);
        }
    }
    let class = |m: &DampedMotion| match (m.grows(), m.swings()) {
        (true, _) => 0,
        (false, true) => 1,
        (false, false) => 2,
    };
    let by = |m: &DampedMotion| if m.swings() { m.l.im } else { m.l.re.abs() };
    out.sort_by(|a, b| class(a).cmp(&class(b)).then(by(a).total_cmp(&by(b))));
    out
}

/// `Q(s)⁻¹ b` as the sum over `all` motions: right when none is missing.
pub fn sum_of_motions(all: &[DampedMotion], s: c64, b: &[c64]) -> Vec<c64> {
    let mut out = vec![c64::default(); b.len()];
    for m in all.iter().filter(|m| !m.left.is_empty()) {
        let by = product(&m.left, b) / (s - m.l);
        out.iter_mut()
            .zip(&m.shape)
            .for_each(|(o, x)| *o += by * *x);
    }
    out
}
