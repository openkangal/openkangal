// SPDX-License-Identifier: AGPL-3.0-or-later
//! Evaluators over a [`Tape`] (docs/design/implicit-core.md §4).
//!
//! Each evaluator keeps its scratch registers between calls, so a loop of
//! evaluations allocates nothing. All of them run the same instructions
//! with the same operation semantics ([`crate::tape`]), so the batch and
//! point results are bit-identical and the interval result always holds
//! them.

use crate::interval::Interval;
use crate::tape::{binary, unary, BinOp, Choice, Instr, Tape, UnOp};
use glam::DVec3;

/// Evaluates one point at a time.
#[derive(Clone, Debug, Default)]
pub struct PointEval {
    slots: Vec<f64>,
}

impl PointEval {
    pub fn new() -> PointEval {
        PointEval::default()
    }

    /// The value of `tape` at `p`.
    pub fn eval(&mut self, tape: &Tape, p: DVec3) -> f64 {
        let s = &mut self.slots;
        s.clear();
        s.reserve(tape.instrs.len());
        for ins in &tape.instrs {
            let v = match *ins {
                Instr::X => p.x,
                Instr::Y => p.y,
                Instr::Z => p.z,
                Instr::Const(c) => c,
                Instr::Unary(op, a) => unary(op, s[a as usize]),
                Instr::Binary(op, a, b) => binary(op, s[a as usize], s[b as usize]),
                Instr::Leaf(l, q) => tape.leaves[l as usize].eval(DVec3::new(
                    s[q[0] as usize],
                    s[q[1] as usize],
                    s[q[2] as usize],
                )),
            };
            s.push(v);
        }
        s[tape.out as usize]
    }
}

/// Evaluates many points: the tape loop outside, the points inside (so the
/// compiler can vectorise the inner loops).
#[derive(Clone, Debug, Default)]
pub struct BatchEval {
    slots: Vec<f64>,
}

/// Points per pass; the slots of one pass stay in cache.
const CHUNK: usize = 128;

impl BatchEval {
    pub fn new() -> BatchEval {
        BatchEval::default()
    }

    /// The values of `tape` at `points`, appended to `out` after clearing it.
    pub fn eval(&mut self, tape: &Tape, points: &[DVec3], out: &mut Vec<f64>) {
        out.clear();
        out.reserve(points.len());
        for chunk in points.chunks(CHUNK) {
            self.chunk(tape, chunk, out);
        }
    }

    fn chunk(&mut self, tape: &Tape, pts: &[DVec3], out: &mut Vec<f64>) {
        let n = pts.len();
        let len = tape.instrs.len();
        self.slots.clear();
        self.slots.resize(len * n, 0.0);
        for (i, ins) in tape.instrs.iter().enumerate() {
            let (before, after) = self.slots.split_at_mut(i * n);
            let dst = &mut after[..n];
            let arg = |a: u32| &before[a as usize * n..a as usize * n + n];
            match *ins {
                Instr::X => dst.iter_mut().zip(pts).for_each(|(d, p)| *d = p.x),
                Instr::Y => dst.iter_mut().zip(pts).for_each(|(d, p)| *d = p.y),
                Instr::Z => dst.iter_mut().zip(pts).for_each(|(d, p)| *d = p.z),
                Instr::Const(c) => dst.fill(c),
                Instr::Unary(op, a) => {
                    let a = arg(a);
                    match op {
                        UnOp::Neg => dst.iter_mut().zip(a).for_each(|(d, x)| *d = -x),
                        UnOp::Abs => dst.iter_mut().zip(a).for_each(|(d, x)| *d = x.abs()),
                        UnOp::Square => dst.iter_mut().zip(a).for_each(|(d, x)| *d = x * x),
                        _ => dst.iter_mut().zip(a).for_each(|(d, &x)| *d = unary(op, x)),
                    }
                }
                Instr::Binary(op, a, b) => {
                    let (a, b) = (arg(a), arg(b));
                    let it = dst.iter_mut().zip(a.iter().zip(b));
                    match op {
                        BinOp::Add => it.for_each(|(d, (x, y))| *d = x + y),
                        BinOp::Sub => it.for_each(|(d, (x, y))| *d = x - y),
                        BinOp::Mul => it.for_each(|(d, (x, y))| *d = x * y),
                        BinOp::Min => it.for_each(|(d, (x, y))| *d = x.min(*y)),
                        BinOp::Max => it.for_each(|(d, (x, y))| *d = x.max(*y)),
                    }
                }
                Instr::Leaf(l, q) => {
                    let leaf = &tape.leaves[l as usize];
                    let (qx, qy, qz) = (arg(q[0]), arg(q[1]), arg(q[2]));
                    for k in 0..n {
                        dst[k] = leaf.eval(DVec3::new(qx[k], qy[k], qz[k]));
                    }
                }
            }
        }
        let o = tape.out as usize * n;
        out.extend_from_slice(&self.slots[o..o + n]);
    }
}

/// Evaluates boxes, recording which side of every `min` / `max` won.
#[derive(Clone, Debug, Default)]
pub struct IntervalEval {
    slots: Vec<Interval>,
    choices: Vec<Choice>,
    decided: usize,
}

impl IntervalEval {
    pub fn new() -> IntervalEval {
        IntervalEval::default()
    }

    /// Every value `tape` takes over the box `[lo, hi]` (conservatively).
    pub fn eval(&mut self, tape: &Tape, lo: DVec3, hi: DVec3) -> Interval {
        let s = &mut self.slots;
        s.clear();
        self.choices.clear();
        self.decided = 0;
        for ins in &tape.instrs {
            let mut choice = Choice::Both;
            let v = match *ins {
                Instr::X => Interval::new(lo.x, hi.x),
                Instr::Y => Interval::new(lo.y, hi.y),
                Instr::Z => Interval::new(lo.z, hi.z),
                Instr::Const(c) => Interval::point(c),
                Instr::Unary(op, a) => {
                    let a = s[a as usize];
                    match op {
                        UnOp::Neg => a.neg(),
                        UnOp::Abs => a.abs(),
                        UnOp::Sqrt => a.sqrt(),
                        UnOp::Square => a.square(),
                        UnOp::Sin => a.sin(),
                        UnOp::Cos => a.cos(),
                        UnOp::Recip => a.recip_pos(),
                        UnOp::Floor => a.floor(),
                    }
                }
                Instr::Binary(op, a, b) => {
                    let (a, b) = (s[a as usize], s[b as usize]);
                    match op {
                        BinOp::Add => a.add(b),
                        BinOp::Sub => a.sub(b),
                        BinOp::Mul => a.mul(b),
                        BinOp::Min => {
                            if a.hi <= b.lo {
                                choice = Choice::Left;
                            } else if b.hi <= a.lo {
                                choice = Choice::Right;
                            }
                            a.min(b)
                        }
                        BinOp::Max => {
                            if a.lo >= b.hi {
                                choice = Choice::Left;
                            } else if b.lo >= a.hi {
                                choice = Choice::Right;
                            }
                            a.max(b)
                        }
                    }
                }
                Instr::Leaf(l, q) => {
                    let (x, y, z) = (s[q[0] as usize], s[q[1] as usize], s[q[2] as usize]);
                    tape.leaves[l as usize]
                        .interval(DVec3::new(x.lo, y.lo, z.lo), DVec3::new(x.hi, y.hi, z.hi))
                }
            };
            if choice != Choice::Both {
                self.decided += 1;
            }
            s.push(v);
            self.choices.push(choice);
        }
        s[tape.out as usize]
    }

    /// The choices of the last evaluation, one per instruction.
    pub fn choices(&self) -> &[Choice] {
        &self.choices
    }

    /// The tape shortened for the last evaluated box, or `None` when no
    /// `min` / `max` was decided (the tape would not change).
    pub fn simplify(&self, tape: &Tape) -> Option<Tape> {
        (self.decided > 0).then(|| tape.simplify(&self.choices))
    }
}

/// A value with its gradient (forward-mode dual number).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Dual {
    v: f64,
    d: DVec3,
}

impl Dual {
    fn c(v: f64) -> Dual {
        Dual { v, d: DVec3::ZERO }
    }
}

/// Evaluates values with gradients.
#[derive(Clone, Debug, Default)]
pub struct GradEval {
    slots: Vec<Dual>,
}

impl GradEval {
    pub fn new() -> GradEval {
        GradEval::default()
    }

    /// The value of `tape` at `p` and its gradient. At kinks (`abs` at 0,
    /// ties of `min` / `max`) one side's derivative is taken; `sqrt` at 0
    /// has gradient 0.
    pub fn eval(&mut self, tape: &Tape, p: DVec3) -> (f64, DVec3) {
        let s = &mut self.slots;
        s.clear();
        for ins in &tape.instrs {
            let v = match *ins {
                Instr::X => Dual {
                    v: p.x,
                    d: DVec3::X,
                },
                Instr::Y => Dual {
                    v: p.y,
                    d: DVec3::Y,
                },
                Instr::Z => Dual {
                    v: p.z,
                    d: DVec3::Z,
                },
                Instr::Const(c) => Dual::c(c),
                Instr::Unary(op, a) => {
                    let a = s[a as usize];
                    let v = unary(op, a.v);
                    let k = match op {
                        UnOp::Neg => -1.0,
                        UnOp::Abs => {
                            if a.v < 0.0 {
                                -1.0
                            } else {
                                1.0
                            }
                        }
                        UnOp::Sqrt => {
                            if v > 0.0 {
                                0.5 / v
                            } else {
                                0.0
                            }
                        }
                        UnOp::Square => 2.0 * a.v,
                        UnOp::Sin => crate::det::cos(a.v),
                        UnOp::Cos => -crate::det::sin(a.v),
                        UnOp::Recip => {
                            if a.v > crate::tape::RECIP_FLOOR {
                                -v * v
                            } else {
                                0.0
                            }
                        }
                        // Piecewise constant.
                        UnOp::Floor => 0.0,
                    };
                    Dual { v, d: a.d * k }
                }
                Instr::Binary(op, a, b) => {
                    let (a, b) = (s[a as usize], s[b as usize]);
                    let v = binary(op, a.v, b.v);
                    let d = match op {
                        BinOp::Add => a.d + b.d,
                        BinOp::Sub => a.d - b.d,
                        BinOp::Mul => a.d * b.v + b.d * a.v,
                        BinOp::Min => {
                            if a.v <= b.v {
                                a.d
                            } else {
                                b.d
                            }
                        }
                        BinOp::Max => {
                            if a.v >= b.v {
                                a.d
                            } else {
                                b.d
                            }
                        }
                    };
                    Dual { v, d }
                }
                Instr::Leaf(l, q) => {
                    let (x, y, z) = (s[q[0] as usize], s[q[1] as usize], s[q[2] as usize]);
                    let at = DVec3::new(x.v, y.v, z.v);
                    let leaf = &tape.leaves[l as usize];
                    let (v, g) = leaf.eval_gradient(at);
                    // Chain rule through the coordinates the leaf sees.
                    Dual {
                        v,
                        d: x.d * g.x + y.d * g.y + z.d * g.z,
                    }
                }
            };
            s.push(v);
        }
        let o = s[tape.out as usize];
        (o.v, o.d)
    }
}

impl Tape {
    /// The value at `p` (allocates; use [`PointEval`] in loops).
    pub fn eval(&self, p: DVec3) -> f64 {
        PointEval::new().eval(self, p)
    }

    /// The value and gradient at `p` (allocates; use [`GradEval`] in loops).
    pub fn gradient(&self, p: DVec3) -> (f64, DVec3) {
        GradEval::new().eval(self, p)
    }

    /// Every value over the box (allocates; use [`IntervalEval`] in loops).
    pub fn interval(&self, lo: DVec3, hi: DVec3) -> Interval {
        IntervalEval::new().eval(self, lo, hi)
    }
}
