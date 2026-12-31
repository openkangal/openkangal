// SPDX-License-Identifier: AGPL-3.0-or-later
//! Runs the steps of a formula over fields for many points at once.

use super::ReadField;
use crate::analysis_fields::Quantity;
use crate::params::expr::{FieldFunc, Func};

/// So many points go through all steps together.
const TOGETHER: usize = 1024;

/// A field that is read.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Reads {
    pub(super) field: usize,
    pub(super) width: usize,
    /// One of its numbers alone.
    pub(super) part: Option<usize>,
    pub(super) factor: f64,
}

/// A step: it takes what it needs from the top of the stack and puts what it
/// gives there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Op {
    Number(f64),
    Field(Reads),
    Neg,
    Add,
    Sub,
    /// By a number on either side.
    Times,
    Over,
    Power,
    Principal(usize),
    /// Of a, b, yes, no: yes where a is less than b, else no.
    Choose,
    /// Min and max take two.
    Call(Func),
}

/// The values of a branch, those of one point side by side.
struct Slab {
    width: usize,
    data: Vec<f64>,
}

impl Slab {
    fn at(&self, i: usize) -> &[f64] {
        &self.data[i * self.width..(i + 1) * self.width]
    }

    fn vector(&self, i: usize) -> glam::DVec3 {
        glam::DVec3::from_slice(self.at(i))
    }

    fn tensor(&self, i: usize) -> [f64; 6] {
        let mut out = [0.0; 6];
        out.copy_from_slice(self.at(i));
        out
    }

    /// What is too large or has no value is not a number, so that no later
    /// step makes a value of it.
    fn cleaned(mut self) -> Slab {
        for v in &mut self.data {
            if !v.is_finite() {
                *v = f64::NAN;
            }
        }
        self
    }
}

pub(super) fn run(ops: &[Op], count: usize, read: ReadField) -> Vec<f64> {
    let mut out = Vec::with_capacity(count);
    let mut first = 0;
    while first < count {
        let n = TOGETHER.min(count - first);
        let mut stack: Vec<Slab> = Vec::new();
        for op in ops {
            let made = step(op, &mut stack, first, n, read);
            stack.push(made.cleaned());
        }
        match stack.pop() {
            Some(s) if s.data.len() == n => out.extend(s.data),
            // The check before leaves one number a point.
            _ => out.resize(out.len() + n, f64::NAN),
        }
        first += n;
    }
    out
}

fn take(stack: &mut Vec<Slab>) -> Slab {
    // The check before pairs every step with what it needs.
    stack.pop().unwrap_or(Slab {
        width: 1,
        data: Vec::new(),
    })
}

/// `f` of the two at the top, number by number.
fn both(stack: &mut Vec<Slab>, f: impl Fn(f64, f64) -> f64) -> Slab {
    let b = take(stack);
    let mut a = take(stack);
    for (a, b) in a.data.iter_mut().zip(&b.data) {
        *a = f(*a, *b);
    }
    a
}

/// `f` of each number at the top.
fn each(stack: &mut Vec<Slab>, f: impl Fn(f64) -> f64) -> Slab {
    let mut a = take(stack);
    a.data.iter_mut().for_each(|v| *v = f(*v));
    a
}

/// Every number of `of` with the one number `by` has at its point.
fn scaled(mut of: Slab, by: &Slab, f: impl Fn(f64, f64) -> f64) -> Slab {
    let width = of.width;
    for (own, by) in of.data.chunks_mut(width).zip(&by.data) {
        own.iter_mut().for_each(|v| *v = f(*v, *by));
    }
    of
}

/// One number a point from the tensor at the top.
fn of_tensor(stack: &mut Vec<Slab>, n: usize, f: impl Fn(&[f64; 6]) -> f64) -> Slab {
    let a = take(stack);
    Slab {
        width: 1,
        data: (0..n)
            .map(|i| {
                let t = a.tensor(i);
                match t.iter().all(|v| v.is_finite()) {
                    true => f(&t),
                    false => f64::NAN,
                }
            })
            .collect(),
    }
}

fn step(op: &Op, stack: &mut Vec<Slab>, first: usize, n: usize, read: ReadField) -> Slab {
    match op {
        Op::Number(v) => Slab {
            width: 1,
            data: vec![*v; n],
        },
        Op::Field(r) => field(r, first, n, read),
        Op::Neg => each(stack, |v| -v),
        Op::Add => both(stack, |a, b| a + b),
        Op::Sub => both(stack, |a, b| a - b),
        Op::Times => {
            let (b, a) = (take(stack), take(stack));
            match a.width {
                1 => scaled(b, &a, |v, by| v * by),
                _ => scaled(a, &b, |v, by| v * by),
            }
        }
        Op::Over => {
            let (b, a) = (take(stack), take(stack));
            scaled(a, &b, |v, by| v / by)
        }
        // A power of 0 would make 1 of what has no value.
        Op::Power => both(stack, |a, b| match a.is_nan() || b.is_nan() {
            true => f64::NAN,
            false => a.powf(b),
        }),
        Op::Principal(which) => {
            let q = [
                Quantity::PrincipalMax,
                Quantity::PrincipalMid,
                Quantity::PrincipalMin,
            ][(*which).min(2)];
            of_tensor(stack, n, |s| q.of_stress(s).unwrap_or(f64::NAN))
        }
        Op::Choose => less(stack, n),
        Op::Call(Func::OfField(f)) => of_field(*f, stack, n),
        Op::Call(f) => plain(*f, stack),
    }
}

fn field(r: &Reads, first: usize, n: usize, read: ReadField) -> Slab {
    let mut all = [f64::NAN; 6];
    let own = r.width.min(6);
    let width = r.part.map_or(own, |_| 1);
    let mut data = Vec::with_capacity(n * width);
    for i in first..first + n {
        all.fill(f64::NAN);
        read(r.field, i, &mut all[..own]);
        match r.part {
            Some(k) => data.push(all[k.min(5)] * r.factor),
            None => data.extend(all[..own].iter().map(|v| v * r.factor)),
        }
    }
    Slab { width, data }
}

/// The smaller or the larger of two; none when one has no value.
fn chosen(a: f64, b: f64, smaller: bool) -> f64 {
    match a.is_nan() || b.is_nan() {
        true => f64::NAN,
        false if smaller => a.min(b),
        false => a.max(b),
    }
}

fn plain(f: Func, stack: &mut Vec<Slab>) -> Slab {
    match f {
        Func::Sin => each(stack, f64::sin),
        Func::Cos => each(stack, f64::cos),
        Func::Tan => each(stack, |v| match v.cos().abs() < 1e-12 {
            true => f64::NAN,
            false => v.tan(),
        }),
        Func::Asin => each(stack, f64::asin),
        Func::Acos => each(stack, f64::acos),
        Func::Atan => each(stack, f64::atan),
        Func::Sqrt => each(stack, f64::sqrt),
        Func::Abs => each(stack, f64::abs),
        Func::Round => each(stack, f64::round),
        // As in formulas of parameters: a rounding below a whole number is it.
        Func::Floor => each(stack, |v| (v + 1e-9).floor()),
        Func::Ceil => each(stack, |v| (v - 1e-9).ceil()),
        Func::Min => both(stack, |a, b| chosen(a, b, true)),
        Func::Max => both(stack, |a, b| chosen(a, b, false)),
        // A text is refused before.
        Func::Text | Func::OfField(_) => take(stack),
    }
}

fn of_field(f: FieldFunc, stack: &mut Vec<Slab>, n: usize) -> Slab {
    let numbers = |data: Vec<f64>| Slab { width: 1, data };
    match f {
        FieldFunc::Exp => each(stack, f64::exp),
        FieldFunc::Ln => each(stack, f64::ln),
        FieldFunc::Log10 => each(stack, f64::log10),
        FieldFunc::Sign => each(stack, |v| match v == 0.0 {
            true => 0.0,
            false => v.signum(),
        }),
        FieldFunc::Atan2 => both(stack, f64::atan2),
        FieldFunc::Mises => of_tensor(stack, n, |s| {
            Quantity::VonMises.of_stress(s).unwrap_or(f64::NAN)
        }),
        FieldFunc::Tresca => of_tensor(stack, n, |s| {
            Quantity::Tresca.of_stress(s).unwrap_or(f64::NAN)
        }),
        FieldFunc::Mean => of_tensor(stack, n, |s| (s[0] + s[1] + s[2]) / 3.0),
        // Which one it is stands in a step of its own.
        FieldFunc::Principal => take(stack),
        FieldFunc::Length => {
            let a = take(stack);
            numbers((0..n).map(|i| a.vector(i).length()).collect())
        }
        FieldFunc::Dot => {
            let (b, a) = (take(stack), take(stack));
            numbers((0..n).map(|i| a.vector(i).dot(b.vector(i))).collect())
        }
        FieldFunc::Cross => {
            let (b, a) = (take(stack), take(stack));
            let of = |i| a.vector(i).cross(b.vector(i)).to_array();
            Slab {
                width: 3,
                data: (0..n).flat_map(of).collect(),
            }
        }
    }
}

/// Of a, b, yes, no at the top: yes where a is less than b, else no.
fn less(stack: &mut Vec<Slab>, n: usize) -> Slab {
    let (no, yes) = (take(stack), take(stack));
    let (b, a) = (take(stack), take(stack));
    let mut data = Vec::with_capacity(yes.data.len());
    for i in 0..n {
        let (a, b) = (a.data[i], b.data[i]);
        // The branch not taken may be without a value there.
        match a.is_nan() || b.is_nan() {
            true => data.resize(data.len() + yes.width, f64::NAN),
            false if a < b => data.extend_from_slice(yes.at(i)),
            false => data.extend_from_slice(no.at(i)),
        }
    }
    Slab {
        width: yes.width,
        data,
    }
}
