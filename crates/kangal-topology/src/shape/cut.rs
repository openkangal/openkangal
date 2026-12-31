// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cut by tools that go straight in from several sides: a voxel is empty where
//! at least one tool reaches it. For each tool the part is what a mould
//! that opens along it would leave ([`Draw`]); the part itself is the product of
//! these (after Langelaar, "Topology optimization for multi-axis machining",
//! 2019, who adds up along the tool; the cube in [`Draw`] keeps many faint voxels
//! from doing that). A tool askew to the grid works in a box of voxels that
//! lies along it.

use super::draw::Draw;
use super::samples::{read, spread};
use crate::problem::{Direction, Tools};
use glam::DVec3;
use kangal_voxel::{threads, Frame};

/// A box of voxels along a tool that comes askew.
struct Askew {
    frame: Frame,
    dims: [usize; 3],
    /// The middle of its first voxel, and its axes; the tool leaves along the
    /// third.
    origin: DVec3,
    axes: [DVec3; 3],
    draw: Draw,
}

impl Askew {
    fn new(frame: &Frame, to: DVec3) -> Askew {
        let across = to.any_orthonormal_vector();
        let axes = [across, to.cross(across), to];
        let (lo, hi) = frame.bounds();
        let half = 0.5 * (hi - lo);
        let dims = axes.map(|a| {
            let reach = 2.0 * a.abs().dot(half);
            (reach / frame.cell).ceil() as usize + 1
        });
        let mut origin = 0.5 * (lo + hi);
        for (a, n) in axes.iter().zip(dims) {
            origin -= *a * (0.5 * (n - 1) as f64 * frame.cell);
        }
        let own = Frame {
            origin: DVec3::ZERO,
            cell: frame.cell,
            dims,
        };
        let up = Direction { axis: 2, up: true };
        Askew {
            frame: *frame,
            dims,
            origin,
            axes,
            draw: Draw::new(&own, up, None),
        }
    }

    /// The place in the grid of voxel `n` of the box.
    fn in_grid(&self, n: usize) -> DVec3 {
        let [nx, ny, _] = self.dims;
        let at = [n % nx, n / nx % ny, n / (nx * ny)];
        let mut p = self.origin;
        for (a, i) in self.axes.iter().zip(at) {
            p += *a * (i as f64 * self.frame.cell);
        }
        self.frame.local(p)
    }

    /// The place in the box of voxel `e` of the grid.
    fn in_box(&self, e: usize) -> DVec3 {
        let p = self.frame.centre(self.frame.cube(e)) - self.origin;
        let [a, b, c] = self.axes;
        DVec3::new(p.dot(a), p.dot(b), p.dot(c)) / self.frame.cell
    }

    fn turned(&self, wanted: &[f32]) -> Vec<f32> {
        filled(self.dims.iter().product(), |n| {
            read(self.frame.dims, wanted, self.in_grid(n)).min(1.0)
        })
    }

    fn left(&self, wanted: &[f32]) -> Vec<f32> {
        let own = self.draw.drawn(&self.turned(wanted));
        filled(wanted.len(), |e| {
            read(self.dims, &own, self.in_box(e)).min(1.0)
        })
    }

    fn back(&self, wanted: &[f32], slope: &[f32]) -> Vec<f32> {
        let mut own = vec![0f32; self.dims.iter().product()];
        for (e, s) in slope.iter().enumerate().filter(|(_, s)| **s != 0.0) {
            spread(self.dims, &mut own, self.in_box(e), *s);
        }
        let own = self.draw.back(&self.turned(wanted), own);
        let mut out = vec![0f32; wanted.len()];
        for (n, s) in own.iter().enumerate().filter(|(_, s)| **s != 0.0) {
            spread(self.frame.dims, &mut out, self.in_grid(n), *s);
        }
        out
    }
}

/// `f(n)` for `count` numbers, on all threads.
fn filled(count: usize, f: impl Fn(usize) -> f32 + Sync) -> Vec<f32> {
    const PIECE: usize = 1 << 12;
    let mut out = vec![0f32; count];
    threads::pieces(&mut out, PIECE, |n, piece| {
        for (i, o) in piece.iter_mut().enumerate() {
            *o = f(n * PIECE + i);
        }
    });
    out
}

enum Tool {
    Straight(Draw),
    Askew(Box<Askew>),
}

impl Tool {
    /// The tool that leaves the part along `to`.
    fn new(frame: &Frame, to: DVec3) -> Tool {
        let axis = (0..3).find(|a| to[*a].abs() > 1.0 - 1e-9);
        match axis {
            Some(axis) => {
                let up = to[axis] > 0.0;
                Tool::Straight(Draw::new(frame, Direction { axis, up }, None))
            }
            None => Tool::Askew(Box::new(Askew::new(frame, to))),
        }
    }

    fn left(&self, wanted: &[f32]) -> Vec<f32> {
        match self {
            Tool::Straight(d) => d.drawn(wanted),
            Tool::Askew(a) => a.left(wanted),
        }
    }

    fn back(&self, wanted: &[f32], slope: Vec<f32>) -> Vec<f32> {
        match self {
            Tool::Straight(d) => d.back(wanted, slope),
            Tool::Askew(a) => a.back(wanted, &slope),
        }
    }
}

pub(crate) struct Cut {
    tools: Vec<Tool>,
}

/// The ways out of the part.
fn ways(tools: Tools) -> Vec<DVec3> {
    let ends = |axis: usize| [DVec3::AXES[axis], -DVec3::AXES[axis]];
    match tools {
        Tools::Ends { axis } => ends(axis).to_vec(),
        Tools::Sides => (0..3).flat_map(ends).collect(),
        Tools::About { axis, count } => {
            let (u, v) = (DVec3::AXES[(axis + 1) % 3], DVec3::AXES[(axis + 2) % 3]);
            let turn = |n: usize| std::f64::consts::TAU * n as f64 / count as f64;
            let way = |n| u * turn(n).cos() + v * turn(n).sin();
            (0..count).map(way).collect()
        }
    }
}

impl Cut {
    pub fn new(frame: &Frame, tools: Tools) -> Cut {
        let tools = ways(tools).into_iter().map(|to| Tool::new(frame, to));
        Cut {
            tools: tools.collect(),
        }
    }

    /// What the tools leave of a full block when they cut out all that is not
    /// `wanted`.
    pub fn left(&self, wanted: &[f32]) -> Vec<f32> {
        let mut out = vec![1f32; wanted.len()];
        for t in &self.tools {
            for (o, v) in out.iter_mut().zip(t.left(wanted)) {
                *o *= v;
            }
        }
        out
    }

    pub fn back(&self, wanted: &[f32], slope: &[f32]) -> Vec<f32> {
        let each: Vec<Vec<f32>> = self.tools.iter().map(|t| t.left(wanted)).collect();
        // The product of those behind each tool.
        let mut behind = vec![vec![1f32; wanted.len()]];
        for own in each.iter().skip(1).rev() {
            let last = &behind[behind.len() - 1];
            let next = last.iter().zip(own).map(|(a, b)| a * b).collect();
            behind.push(next);
        }
        let mut before = vec![1f32; wanted.len()];
        let mut out = vec![0f32; wanted.len()];
        for ((t, own), behind) in self.tools.iter().zip(&each).zip(behind.iter().rev()) {
            let others = before.iter().zip(behind);
            let part = slope.iter().zip(others).map(|(s, (a, b))| s * a * b);
            let part = t.back(wanted, part.collect());
            out.iter_mut().zip(part).for_each(|(o, p)| *o += p);
            before.iter_mut().zip(own).for_each(|(b, o)| *b *= o);
        }
        out
    }
}
