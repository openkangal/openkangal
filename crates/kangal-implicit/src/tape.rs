// SPDX-License-Identifier: AGPL-3.0-or-later
//! The tape: an expression lowered to a linear list of instructions in SSA
//! form (docs/design/implicit-core.md §4).
//!
//! Instruction `i` writes slot `i` and reads only earlier slots, so the
//! register count is the instruction count. Every evaluator (point, batch,
//! interval, gradient) runs the same tape. Primitives are lowered to plain
//! arithmetic (`sqrt`, `abs`, `min`, `max`, ...); transforms become
//! arithmetic on the coordinates; equal instructions are emitted once and
//! constant operands are folded.
//!
//! A node used under several transforms is lowered once per distinct
//! coordinate frame. Frames are kept as affine maps of `X Y Z` (nested
//! translations, rotations and scales compose into one map), so a node
//! reached along many paths with the same accumulated transform is lowered
//! once: the DAG is never expanded into a tree. A tape is capped at
//! [`MAX_INSTRUCTIONS`]; past it, building fails with
//! [`BuildError::TooLarge`] instead of exhausting memory.
//!
//! A tape can be **shortened** for a box: after an interval evaluation over
//! the box, every `min` / `max` whose one side won everywhere is replaced by
//! that side and the code only the other side needed is dropped
//! ([`Tape::simplify`]). Inside the box the shorter tape gives the same
//! bits as the full one.

use crate::dag::{Graph, LatticeKind, NodeId, Op};
use crate::det;
use crate::error::BuildError;
use crate::leaf::DistanceLeaf;
use glam::{DMat3, DVec3};
use std::collections::HashMap;
use std::sync::Arc;

mod waves;

/// The most instructions a tape may have. A batch evaluation holds 128
/// values per instruction, so this keeps it under about 200 MB.
pub const MAX_INSTRUCTIONS: usize = 200_000;

/// The most (node, coordinate frame) pairs lowered for one tape: bounds the
/// lowering work even when the instructions they emit are shared.
pub const MAX_LOWERED: usize = 1_000_000;

/// One-argument operations.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UnOp {
    Neg,
    Abs,
    /// `sqrt(max(x, 0))`: total, never NaN.
    Sqrt,
    Square,
    Sin,
    Cos,
    /// `1 / max(x, RECIP_FLOOR)`: the reciprocal of a positive value,
    /// total (never infinite or NaN).
    Recip,
    /// `floor(x)` (the fold of a periodic lattice).
    Floor,
}

/// The least argument [`UnOp::Recip`] divides by.
pub const RECIP_FLOOR: f64 = 1e-12;

/// Two-argument operations.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Min,
    Max,
}

/// One instruction; arguments are slot numbers of earlier instructions.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Instr {
    X,
    Y,
    Z,
    Const(f64),
    Unary(UnOp, u32),
    Binary(BinOp, u32, u32),
    /// Leaf `0` of the tape's leaves at the point in slots `1`.
    Leaf(u32, [u32; 3]),
}

impl Instr {
    /// The slots this instruction reads.
    pub fn args(&self) -> impl Iterator<Item = u32> {
        let (v, n): ([u32; 3], usize) = match *self {
            Instr::Unary(_, a) => ([a, 0, 0], 1),
            Instr::Binary(_, a, b) => ([a, b, 0], 2),
            Instr::Leaf(_, p) => (p, 3),
            _ => ([0; 3], 0),
        };
        v.into_iter().take(n)
    }

    fn map_args(self, f: impl Fn(u32) -> u32) -> Instr {
        match self {
            Instr::Unary(op, a) => Instr::Unary(op, f(a)),
            Instr::Binary(op, a, b) => Instr::Binary(op, f(a), f(b)),
            Instr::Leaf(l, p) => Instr::Leaf(l, p.map(f)),
            other => other,
        }
    }
}

/// Point semantics of a unary op (shared by every scalar evaluator).
#[inline]
pub(crate) fn unary(op: UnOp, x: f64) -> f64 {
    match op {
        UnOp::Neg => -x,
        UnOp::Abs => x.abs(),
        UnOp::Sqrt => x.max(0.0).sqrt(),
        UnOp::Square => x * x,
        UnOp::Sin => det::sin(x),
        UnOp::Cos => det::cos(x),
        UnOp::Recip => 1.0 / x.max(RECIP_FLOOR),
        UnOp::Floor => x.floor(),
    }
}

/// Point semantics of a binary op.
#[inline]
pub(crate) fn binary(op: BinOp, a: f64, b: f64) -> f64 {
    match op {
        BinOp::Add => a + b,
        BinOp::Sub => a - b,
        BinOp::Mul => a * b,
        BinOp::Min => a.min(b),
        BinOp::Max => a.max(b),
    }
}

/// Which side of a `min` / `max` won over a whole box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Both,
    Left,
    Right,
}

/// A compiled expression.
#[derive(Clone, Debug)]
pub struct Tape {
    pub(crate) instrs: Vec<Instr>,
    pub(crate) out: u32,
    pub(crate) leaves: Arc<[Arc<dyn DistanceLeaf>]>,
}

impl Tape {
    /// Compiles `root` of `graph`.
    pub fn new(graph: &Graph, root: NodeId) -> Result<Tape, BuildError> {
        graph.node(root).ok_or(BuildError::UnknownNode(root))?;
        let mut b = Builder::default();
        let world = [b.emit(Instr::X), b.emit(Instr::Y), b.emit(Instr::Z)];
        let mut lower = Lower {
            graph,
            b,
            world,
            frames: Vec::new(),
            frame_ids: HashMap::new(),
            memo: HashMap::new(),
        };
        let identity = lower.frame(Affine {
            m: DMat3::IDENTITY,
            t: DVec3::ZERO,
        });
        let out = lower.run(root, identity)?;
        Ok(Tape {
            instrs: lower.b.instrs,
            out,
            leaves: graph.leaves().to_vec().into(),
        })
    }

    /// Number of instructions (and registers).
    pub fn len(&self) -> usize {
        self.instrs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.instrs.is_empty()
    }

    pub fn instrs(&self) -> &[Instr] {
        &self.instrs
    }

    /// The slot holding the result.
    pub fn output(&self) -> u32 {
        self.out
    }

    pub fn leaves(&self) -> &[Arc<dyn DistanceLeaf>] {
        &self.leaves
    }

    /// The tape with every `min` / `max` whose `choices` entry names one
    /// side replaced by that side, and dead instructions dropped. `choices`
    /// has one entry per instruction (from an interval evaluation).
    pub fn simplify(&self, choices: &[Choice]) -> Tape {
        let n = self.instrs.len();
        let mut alias: Vec<u32> = (0..n as u32).collect();
        for (i, ins) in self.instrs.iter().enumerate() {
            if let Instr::Binary(BinOp::Min | BinOp::Max, a, b) = *ins {
                match choices.get(i).copied().unwrap_or(Choice::Both) {
                    Choice::Left => alias[i] = alias[a as usize],
                    Choice::Right => alias[i] = alias[b as usize],
                    Choice::Both => {}
                }
            }
        }
        let mut live = vec![false; n];
        live[alias[self.out as usize] as usize] = true;
        for i in (0..n).rev() {
            if live[i] && alias[i] as usize == i {
                for a in self.instrs[i].args() {
                    live[alias[a as usize] as usize] = true;
                }
            }
        }
        let mut new_index = vec![u32::MAX; n];
        let mut instrs = Vec::new();
        for i in 0..n {
            if live[i] && alias[i] as usize == i {
                new_index[i] = instrs.len() as u32;
                instrs.push(self.instrs[i].map_args(|a| new_index[alias[a as usize] as usize]));
            }
        }
        Tape {
            instrs,
            out: new_index[alias[self.out as usize] as usize],
            leaves: self.leaves.clone(),
        }
    }

    /// This tape intersected with the box `[lo, hi]` (by its six planes, a
    /// bound): the zero set is closed even where the shape leaves the box.
    pub fn clipped(&self, lo: DVec3, hi: DVec3) -> Tape {
        let mut b = Builder {
            instrs: self.instrs.clone(),
            cse: HashMap::new(),
        };
        for (i, ins) in self.instrs.iter().enumerate() {
            b.cse.insert(key(ins), i as u32);
        }
        let p = [b.emit(Instr::X), b.emit(Instr::Y), b.emit(Instr::Z)];
        let mut acc = self.out;
        for k in 0..3 {
            let below = b.c(lo[k]);
            let below = b.sub(below, p[k]);
            let above = b.c(hi[k]);
            let above = b.sub(p[k], above);
            let side = b.max(below, above);
            acc = b.max(acc, side);
        }
        Tape {
            instrs: b.instrs,
            out: acc,
            leaves: self.leaves.clone(),
        }
    }
}

type Key = (u8, u8, u32, u32, u64);

fn key(i: &Instr) -> Key {
    match *i {
        Instr::X => (0, 0, 0, 0, 0),
        Instr::Y => (1, 0, 0, 0, 0),
        Instr::Z => (2, 0, 0, 0, 0),
        Instr::Const(c) => (3, 0, 0, 0, c.to_bits()),
        Instr::Unary(op, a) => (4, op as u8, a, 0, 0),
        Instr::Binary(op, a, b) => (5, op as u8, a, b, 0),
        Instr::Leaf(l, p) => (6, 0, p[0], p[1], (l as u64) << 32 | p[2] as u64),
    }
}

/// Emits instructions with common-subexpression elimination and constant
/// folding.
#[derive(Default)]
struct Builder {
    instrs: Vec<Instr>,
    cse: HashMap<Key, u32>,
}

impl Builder {
    fn emit(&mut self, i: Instr) -> u32 {
        // Commutative operations take their arguments in order.
        let i = match i {
            Instr::Binary(op @ (BinOp::Add | BinOp::Mul | BinOp::Min | BinOp::Max), a, b)
                if b < a =>
            {
                Instr::Binary(op, b, a)
            }
            other => other,
        };
        let k = key(&i);
        if let Some(&r) = self.cse.get(&k) {
            return r;
        }
        let r = self.instrs.len() as u32;
        self.instrs.push(i);
        self.cse.insert(k, r);
        r
    }

    fn constant(&self, r: u32) -> Option<f64> {
        match self.instrs[r as usize] {
            Instr::Const(c) => Some(c),
            _ => None,
        }
    }

    fn c(&mut self, v: f64) -> u32 {
        self.emit(Instr::Const(v))
    }

    fn un(&mut self, op: UnOp, a: u32) -> u32 {
        match self.constant(a) {
            Some(x) => self.c(unary(op, x)),
            None => self.emit(Instr::Unary(op, a)),
        }
    }

    fn bin(&mut self, op: BinOp, a: u32, b: u32) -> u32 {
        match (self.constant(a), self.constant(b)) {
            (Some(x), Some(y)) => self.c(binary(op, x, y)),
            (_, Some(y)) if y == 0.0 && matches!(op, BinOp::Add | BinOp::Sub) => a,
            (Some(x), _) if x == 0.0 && op == BinOp::Add => b,
            (_, Some(y)) if y == 1.0 && op == BinOp::Mul => a,
            (Some(x), _) if x == 1.0 && op == BinOp::Mul => b,
            _ => self.emit(Instr::Binary(op, a, b)),
        }
    }

    fn neg(&mut self, a: u32) -> u32 {
        self.un(UnOp::Neg, a)
    }
    fn abs(&mut self, a: u32) -> u32 {
        self.un(UnOp::Abs, a)
    }
    fn sqrt(&mut self, a: u32) -> u32 {
        self.un(UnOp::Sqrt, a)
    }
    fn sq(&mut self, a: u32) -> u32 {
        self.un(UnOp::Square, a)
    }
    fn add(&mut self, a: u32, b: u32) -> u32 {
        self.bin(BinOp::Add, a, b)
    }
    fn sub(&mut self, a: u32, b: u32) -> u32 {
        self.bin(BinOp::Sub, a, b)
    }
    fn mul(&mut self, a: u32, b: u32) -> u32 {
        self.bin(BinOp::Mul, a, b)
    }
    fn min(&mut self, a: u32, b: u32) -> u32 {
        self.bin(BinOp::Min, a, b)
    }
    fn max(&mut self, a: u32, b: u32) -> u32 {
        self.bin(BinOp::Max, a, b)
    }
    fn subc(&mut self, a: u32, v: f64) -> u32 {
        let c = self.c(v);
        self.sub(a, c)
    }
    fn mulc(&mut self, a: u32, v: f64) -> u32 {
        let c = self.c(v);
        self.mul(a, c)
    }
    fn maxc(&mut self, a: u32, v: f64) -> u32 {
        let c = self.c(v);
        self.max(a, c)
    }
    fn minc(&mut self, a: u32, v: f64) -> u32 {
        let c = self.c(v);
        self.min(a, c)
    }

    fn len2(&mut self, x: u32, y: u32) -> u32 {
        let (x2, y2) = (self.sq(x), self.sq(y));
        let s = self.add(x2, y2);
        self.sqrt(s)
    }

    fn len3(&mut self, x: u32, y: u32, z: u32) -> u32 {
        let (x2, y2, z2) = (self.sq(x), self.sq(y), self.sq(z));
        let s = self.add(x2, y2);
        let s = self.add(s, z2);
        self.sqrt(s)
    }

    /// `Σ coef_k · reg_k`, skipping zero coefficients.
    fn linear(&mut self, coef: [f64; 3], regs: [u32; 3], plus: f64) -> u32 {
        let mut acc: Option<u32> = None;
        for k in 0..3 {
            if coef[k] == 0.0 {
                continue;
            }
            let t = self.mulc(regs[k], coef[k]);
            acc = Some(match acc {
                None => t,
                Some(a) => self.add(a, t),
            });
        }
        let acc = acc.unwrap_or_else(|| self.c(0.0));
        let p = self.c(plus);
        self.add(acc, p)
    }

    /// Distance from the 2D point `(px, py)` to the segment `a b` (used by
    /// the cone).
    fn seg_dist(&mut self, px: u32, py: u32, a: [f64; 2], b: [f64; 2]) -> u32 {
        let d = [b[0] - a[0], b[1] - a[1]];
        let dd = d[0] * d[0] + d[1] * d[1];
        let rx = self.subc(px, a[0]);
        let ry = self.subc(py, a[1]);
        if dd == 0.0 {
            return self.len2(rx, ry);
        }
        let t = self.linear([d[0] / dd, d[1] / dd, 0.0], [rx, ry, rx], 0.0);
        let t = self.maxc(t, 0.0);
        let t = self.minc(t, 1.0);
        let tx = self.mulc(t, d[0]);
        let ty = self.mulc(t, d[1]);
        let ex = self.sub(rx, tx);
        let ey = self.sub(ry, ty);
        self.len2(ex, ey)
    }
}

/// A coordinate frame: the point a node sees is `m · world + t`.
#[derive(Clone, Copy, Debug)]
struct Affine {
    m: DMat3,
    t: DVec3,
}

impl Affine {
    /// The bits that name the frame (`-0` and `0` are the same frame).
    fn key(&self) -> [u64; 12] {
        let m = self.m.to_cols_array();
        let mut k = [0u64; 12];
        for (i, v) in m.iter().chain(self.t.as_ref()).enumerate() {
            k[i] = (v + 0.0).to_bits();
        }
        k
    }
}

/// Lowers graph nodes under coordinate frames, without recursion.
struct Lower<'g> {
    graph: &'g Graph,
    b: Builder,
    /// The slots of `X Y Z`.
    world: [u32; 3],
    /// Each frame and, once emitted, the slots of its coordinates.
    frames: Vec<(Affine, Option<[u32; 3]>)>,
    frame_ids: HashMap<[u64; 12], u32>,
    memo: HashMap<(NodeId, u32), u32>,
}

impl Lower<'_> {
    fn op(&self, n: NodeId) -> &Op {
        &self.graph.node(n).expect("checked node").op
    }

    /// The id of frame `a` (made when new).
    fn frame(&mut self, a: Affine) -> u32 {
        let k = a.key();
        if let Some(&id) = self.frame_ids.get(&k) {
            return id;
        }
        let id = self.frames.len() as u32;
        self.frames.push((a, None));
        self.frame_ids.insert(k, id);
        id
    }

    /// The slots of the coordinates in frame `f` (emitted once).
    fn coords(&mut self, f: u32) -> [u32; 3] {
        let (a, done) = self.frames[f as usize];
        if let Some(p) = done {
            return p;
        }
        let w = self.world;
        let p = [0, 1, 2].map(|k| {
            let r = a.m.row(k);
            // Zero terms are left out and unit ones read the slot as it
            // is, so the identity frame is `X Y Z` and one translation is
            // one subtraction per axis.
            let mut acc: Option<u32> = None;
            for (j, c) in [r.x, r.y, r.z].into_iter().enumerate() {
                if c == 0.0 {
                    continue;
                }
                let term = if c == 1.0 { w[j] } else { self.b.mulc(w[j], c) };
                acc = Some(match acc {
                    None => term,
                    Some(s) => self.b.add(s, term),
                });
            }
            let acc = acc.unwrap_or_else(|| self.b.c(0.0));
            if a.t[k] == 0.0 {
                acc
            } else {
                self.b.subc(acc, -a.t[k])
            }
        });
        self.frames[f as usize].1 = Some(p);
        p
    }

    /// The frame the children of `n` see.
    fn child_frame(&mut self, n: NodeId, f: u32) -> u32 {
        let a = self.frames[f as usize].0;
        let child = match *self.op(n) {
            Op::Translate { by, .. } => Affine {
                m: a.m,
                t: a.t - by,
            },
            Op::Rotate { rotation, .. } => {
                // The child is evaluated at the inverse rotation of p.
                let r = DMat3::from_quat(rotation.conjugate());
                Affine {
                    m: r * a.m,
                    t: r * a.t,
                }
            }
            Op::Scale { factor, .. } => {
                let s = DMat3::from_diagonal(factor.recip());
                Affine {
                    m: s * a.m,
                    t: s * a.t,
                }
            }
            _ => return f,
        };
        self.frame(child)
    }

    fn run(&mut self, root: NodeId, frame: u32) -> Result<u32, BuildError> {
        let mut stack = vec![(root, frame, false)];
        while let Some((n, f, ready)) = stack.pop() {
            if self.memo.contains_key(&(n, f)) {
                continue;
            }
            if self.memo.len() >= MAX_LOWERED {
                return Err(BuildError::TooLarge { limit: MAX_LOWERED });
            }
            if ready {
                let r = self.emit_node(n, f);
                if self.b.instrs.len() > MAX_INSTRUCTIONS {
                    return Err(BuildError::TooLarge {
                        limit: MAX_INSTRUCTIONS,
                    });
                }
                self.memo.insert((n, f), r);
                continue;
            }
            stack.push((n, f, true));
            let cf = self.child_frame(n, f);
            for c in self.op(n).children() {
                if !self.memo.contains_key(&(c, cf)) {
                    stack.push((c, cf, false));
                }
            }
        }
        Ok(self.memo[&(root, frame)])
    }

    fn emit_node(&mut self, n: NodeId, f: u32) -> u32 {
        let cf = self.child_frame(n, f);
        let child = |l: &Self, c: NodeId| l.memo[&(c, cf)];
        // Only primitives, fields and leaves read the coordinates.
        let p = if self.op(n).reads_point() {
            self.coords(f)
        } else {
            [0; 3]
        };
        let [x, y, z] = p;
        let op = self.op(n).clone();
        let b = &mut self.b;
        match op {
            Op::Sphere { radius } => {
                let l = b.len3(x, y, z);
                b.subc(l, radius)
            }
            Op::Box { half } => box_sdf(b, p, half),
            Op::RoundedBox { half, radius } => {
                let d = box_sdf(b, p, half - DVec3::splat(radius));
                b.subc(d, radius)
            }
            Op::Cylinder {
                radius,
                half_height,
            } => {
                let r = b.len2(x, y);
                let dx = b.subc(r, radius);
                let az = b.abs(z);
                let dy = b.subc(az, half_height);
                let m = b.max(dx, dy);
                let inside = b.minc(m, 0.0);
                let ox = b.maxc(dx, 0.0);
                let oy = b.maxc(dy, 0.0);
                let out = b.len2(ox, oy);
                b.add(inside, out)
            }
            Op::Cone {
                r_bottom,
                r_top,
                half_height: h,
            } => {
                // In the half plane (ρ, z): a convex quadrilateral. Inside,
                // the distance is the largest signed line distance `s`;
                // outside, the nearest segment `m`. As `m = -s` inside,
                // `max(s, m + 2 min(s, 0))` is the signed distance.
                let rho = b.len2(x, y);
                let bottom = b.neg(z);
                let bottom = b.subc(bottom, h);
                let top = b.subc(z, h);
                let (dr, dz) = (r_top - r_bottom, 2.0 * h);
                let len = (dr * dr + dz * dz).sqrt();
                let slant = b.linear(
                    [dz / len, -dr / len, 0.0],
                    [rho, z, z],
                    -(dz * r_bottom - dr * -h) / len,
                );
                let s = b.max(bottom, top);
                let s = b.max(s, slant);
                let m1 = b.seg_dist(rho, z, [0.0, -h], [r_bottom, -h]);
                let m2 = b.seg_dist(rho, z, [r_bottom, -h], [r_top, h]);
                let m3 = b.seg_dist(rho, z, [r_top, h], [0.0, h]);
                let m = b.min(m1, m2);
                let m = b.min(m, m3);
                let neg = b.minc(s, 0.0);
                let twice = b.mulc(neg, 2.0);
                let alt = b.add(m, twice);
                b.max(s, alt)
            }
            Op::Torus { major, minor } => {
                let r = b.len2(x, y);
                let q = b.subc(r, major);
                let l = b.len2(q, z);
                b.subc(l, minor)
            }
            Op::HalfSpace { normal, offset } => {
                b.linear([normal.x, normal.y, normal.z], p, -offset)
            }
            Op::Union(l, r) => {
                let (l, r) = (child(self, l), child(self, r));
                self.b.min(l, r)
            }
            Op::Intersection(l, r) => {
                let (l, r) = (child(self, l), child(self, r));
                self.b.max(l, r)
            }
            Op::Difference(l, r) => {
                let (l, r) = (child(self, l), child(self, r));
                let nr = self.b.neg(r);
                self.b.max(l, nr)
            }
            Op::SmoothUnion { a, b: c, radius } => {
                let (l, r) = (child(self, a), child(self, c));
                smin(&mut self.b, l, r, radius)
            }
            Op::SmoothDifference { a, b: c, radius } => {
                // smax(a, -b) = -smin(-a, b)
                let (l, r) = (child(self, a), child(self, c));
                let nl = self.b.neg(l);
                let m = smin(&mut self.b, nl, r, radius);
                self.b.neg(m)
            }
            Op::Offset { a, distance } => {
                let v = child(self, a);
                self.b.subc(v, distance)
            }
            Op::Shell { a, thickness } => {
                // abs(f + t/2) - t/2: the skin between f = -t and f = 0.
                let v = child(self, a);
                let c = self.b.c(thickness * 0.5);
                let s = self.b.add(v, c);
                let s = self.b.abs(s);
                self.b.sub(s, c)
            }
            Op::Translate { a, .. } | Op::Rotate { a, .. } => child(self, a),
            Op::Scale { a, factor } => {
                let v = child(self, a);
                self.b.mulc(v, factor.min_element())
            }
            Op::Tpms {
                kind,
                cell,
                thickness,
            } => waves::sheet(b, p, kind, cell, thickness),
            Op::TpmsSide { kind, cell } => waves::side(b, p, kind, cell),
            Op::Remap { a, from, to } => {
                let v = child(self, a);
                let slope = (to[1] - to[0]) / (from[1] - from[0]);
                let m = self.b.mulc(v, slope);
                let c = self.b.c(to[0] - from[0] * slope);
                self.b.add(m, c)
            }
            Op::Clamp { a, lo, hi } => {
                let v = child(self, a);
                let v = self.b.minc(v, hi);
                self.b.maxc(v, lo)
            }
            Op::Leaf(i) => b.emit(Instr::Leaf(i, p)),
            Op::Axis { origin, dir } => b.linear([dir.x, dir.y, dir.z], p, -dir.dot(origin)),
            Op::Constant(v) => b.c(v),
            Op::Add(l, r) => {
                let (l, r) = (child(self, l), child(self, r));
                self.b.add(l, r)
            }
            Op::Mul(l, r) => {
                let (l, r) = (child(self, l), child(self, r));
                self.b.mul(l, r)
            }
            Op::Mix { a, b: c, t } => {
                let (l, r, t) = (child(self, a), child(self, c), child(self, t));
                let t = self.b.maxc(t, 0.0);
                let t = self.b.minc(t, 1.0);
                let d = self.b.sub(r, l);
                let d = self.b.mul(d, t);
                self.b.add(l, d)
            }
            Op::Distance(a) => {
                let v = child(self, a);
                self.b.abs(v)
            }
            Op::ShellField { a, thickness } => {
                let (v, t) = (child(self, a), child(self, thickness));
                let h = self.b.mulc(t, 0.5);
                let s = self.b.add(v, h);
                let s = self.b.abs(s);
                self.b.sub(s, h)
            }
            Op::TpmsGraded {
                kind,
                grading,
                thickness,
            } => {
                let t = child(self, thickness);
                waves::graded(&mut self.b, p, kind, &grading, t)
            }
            Op::Lattice {
                kind,
                cell,
                radius,
                blend,
            } => {
                let r = child(self, radius);
                lattice(&mut self.b, p, kind, cell, r, blend)
            }
        }
    }
}

/// Exact box distance with half extents `half` at the point `p`.
fn box_sdf(b: &mut Builder, p: [u32; 3], half: DVec3) -> u32 {
    let q = [0, 1, 2].map(|k| {
        let a = b.abs(p[k]);
        b.subc(a, half[k])
    });
    let o = q.map(|v| b.maxc(v, 0.0));
    let out = b.len3(o[0], o[1], o[2]);
    let m = b.max(q[1], q[2]);
    let m = b.max(q[0], m);
    let inside = b.minc(m, 0.0);
    b.add(out, inside)
}

/// Polynomial smooth minimum: `min(a, b) - h² r / 4` with
/// `h = max(r - |a - b|, 0) / r`.
fn smin(b: &mut Builder, l: u32, r: u32, radius: f64) -> u32 {
    let d = b.sub(l, r);
    let d = b.abs(d);
    let rc = b.c(radius);
    let h = b.sub(rc, d);
    let h = b.maxc(h, 0.0);
    let h2 = b.sq(h);
    let corr = b.mulc(h2, 0.25 / radius);
    let m = b.min(l, r);
    b.sub(m, corr)
}

/// The struts of one eighth of a unit cell, `[0, 1]³` in units of half
/// the cell, and the nodes there.
pub(crate) fn octant(kind: LatticeKind) -> (&'static [[[f64; 3]; 2]], &'static [[f64; 3]]) {
    const O: [f64; 3] = [0.0, 0.0, 0.0];
    match kind {
        LatticeKind::Cubic => (
            &[
                [O, [1.0, 0.0, 0.0]],
                [O, [0.0, 1.0, 0.0]],
                [O, [0.0, 0.0, 1.0]],
            ],
            &[O],
        ),
        LatticeKind::Bcc => (&[[O, [1.0, 1.0, 1.0]]], &[O, [1.0, 1.0, 1.0]]),
        LatticeKind::Fcc => (
            &[
                [O, [1.0, 1.0, 0.0]],
                [O, [1.0, 0.0, 1.0]],
                [O, [0.0, 1.0, 1.0]],
            ],
            &[O, [1.0, 1.0, 0.0], [1.0, 0.0, 1.0], [0.0, 1.0, 1.0]],
        ),
        LatticeKind::Octet => (
            &[
                [O, [1.0, 1.0, 0.0]],
                [O, [1.0, 0.0, 1.0]],
                [O, [0.0, 1.0, 1.0]],
                [[1.0, 1.0, 0.0], [1.0, 0.0, 1.0]],
                [[1.0, 1.0, 0.0], [0.0, 1.0, 1.0]],
                [[1.0, 0.0, 1.0], [0.0, 1.0, 1.0]],
            ],
            &[O, [1.0, 1.0, 0.0], [1.0, 0.0, 1.0], [0.0, 1.0, 1.0]],
        ),
        LatticeKind::Kelvin => (
            &[
                [[0.5, 0.0, 1.0], [1.0, 0.0, 0.5]],
                [[1.0, 0.0, 0.5], [1.0, 0.5, 0.0]],
                [[1.0, 0.5, 0.0], [0.5, 1.0, 0.0]],
                [[0.5, 1.0, 0.0], [0.0, 1.0, 0.5]],
                [[0.0, 1.0, 0.5], [0.0, 0.5, 1.0]],
                [[0.0, 0.5, 1.0], [0.5, 0.0, 1.0]],
            ],
            &[
                [0.5, 0.0, 1.0],
                [1.0, 0.0, 0.5],
                [1.0, 0.5, 0.0],
                [0.5, 1.0, 0.0],
                [0.0, 1.0, 0.5],
                [0.0, 0.5, 1.0],
            ],
        ),
    }
}

/// Distance from the point `q` to the segment `a b`.
fn seg_dist3(b: &mut Builder, q: [u32; 3], a: DVec3, e: DVec3) -> u32 {
    let d = e - a;
    let r = [0, 1, 2].map(|k| b.subc(q[k], a[k]));
    let dd = d.length_squared();
    let t = b.linear([d.x / dd, d.y / dd, d.z / dd], r, 0.0);
    let t = b.maxc(t, 0.0);
    let t = b.minc(t, 1.0);
    let w = [0, 1, 2].map(|k| {
        let s = b.mulc(t, d[k]);
        b.sub(r[k], s)
    });
    b.len3(w[0], w[1], w[2])
}

/// A beam lattice at `p` with strut radius `r` (a register).
///
/// Every unit cell has the mirror planes `x = 0` and `x = cell / 2` (and
/// the same in y and z), so `q = |x − cell · round(x / cell)|` per axis
/// folds the point into `[0, cell/2]³`, and the distance to the whole
/// lattice is the distance to the struts of that eighth: a point of a
/// mirror group's chamber is never nearer to an image of a strut than to
/// the strut itself.
fn lattice(b: &mut Builder, p: [u32; 3], kind: LatticeKind, cell: f64, r: u32, blend: f64) -> u32 {
    let h = 0.5 * cell;
    let q = p.map(|x| {
        let n = b.mulc(x, 1.0 / cell);
        let half = b.c(0.5);
        let n = b.add(n, half);
        let n = b.un(UnOp::Floor, n);
        let n = b.mulc(n, cell);
        let t = b.sub(x, n);
        b.abs(t)
    });
    let (struts, nodes) = octant(kind);
    let v = |a: [f64; 3]| DVec3::from_array(a) * h;
    let mut d: Option<u32> = None;
    for s in struts {
        let e = seg_dist3(b, q, v(s[0]), v(s[1]));
        d = Some(match d {
            None => e,
            Some(x) => b.min(x, e),
        });
    }
    let d = d.expect("every cell has struts");
    let beams = b.sub(d, r);
    if blend <= 0.0 {
        return beams;
    }
    // Node balls of the strut radius, blended into the struts: a fillet
    // where struts meet. Both sides are distances to whole (mirror
    // symmetric) sets, so the blend has no crease on the mirror planes.
    let mut n: Option<u32> = None;
    for c in nodes {
        let c = v(*c);
        let w = [0, 1, 2].map(|k| b.subc(q[k], c[k]));
        let e = b.len3(w[0], w[1], w[2]);
        n = Some(match n {
            None => e,
            Some(x) => b.min(x, e),
        });
    }
    let balls = b.sub(n.expect("every cell has nodes"), r);
    smin(b, beams, balls, blend)
}
