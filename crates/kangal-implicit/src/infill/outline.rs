// SPDX-License-Identifier: AGPL-3.0-or-later
//! How deep a place lies under the outline of a body at its height along the
//! build direction (docs/design/infill.md, *Along the outline*).
//!
//! The body is read layer by layer. In a layer the places where the outline
//! crosses the grid give every node beside it its nearest point; these are
//! handed on from node to node, so depths are true ones and not steps.

use super::Axes;
use glam::{DVec2, DVec3};
use kangal_voxel::{threads, Dense, Frame, Range};
use std::fmt;

/// The body in layers.
#[derive(Debug)]
pub struct Outline {
    axes: Axes,
    /// Above zero inside, in the axes of the fill.
    depths: Dense<f32>,
    range: Range,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutlineError {
    /// Nothing inside, or a box without a size.
    Empty,
    Stopped,
}

impl fmt::Display for OutlineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            OutlineError::Empty => "the body has no outline",
            OutlineError::Stopped => "stopped",
        })
    }
}

impl std::error::Error for OutlineError {}

/// The nodes along the longest side, and all together, at most.
const LONGEST: f64 = 200.0;
const MOST: f64 = 3e6;

/// What stands for no outline at a height.
const NONE: f32 = -1e30;

impl Outline {
    /// The outlines of the body where `value` is below zero, within the box
    /// `lo`, `hi` of the part. `true_distance` says that the values are
    /// distances or less, which spares most of them.
    pub fn new(
        axes: Axes,
        (lo, hi): (DVec3, DVec3),
        true_distance: bool,
        value: &(dyn Fn(DVec3) -> f64 + Sync),
        stopped: &(dyn Fn() -> bool + Sync),
    ) -> Result<Outline, OutlineError> {
        let (a, b) = axes.local_box(lo, hi);
        let size = b - a;
        if !(size.is_finite() && size.min_element() > 0.0) {
            return Err(OutlineError::Empty);
        }
        let mut step = size.max_element() / LONGEST;
        while size.element_product() > MOST * step * step * step {
            step *= 1.05;
        }
        let frame = Frame::around(a, b, step, 1).map_err(|_| OutlineError::Empty)?;
        let layers = threads::map(frame.dims[2], |k| {
            if stopped() {
                return Vec::new();
            }
            layer(&frame, k, true_distance, &|q| value(axes.world(q)))
        });
        if stopped() {
            return Err(OutlineError::Stopped);
        }
        let values = layers.concat();
        if !values.iter().any(|v| *v > 0.0) {
            return Err(OutlineError::Empty);
        }
        let depths = Dense::new(frame, values);
        let range = Range::of(&depths);
        Ok(Outline {
            axes,
            depths,
            range,
        })
    }

    pub fn axes(&self) -> &Axes {
        &self.axes
    }

    /// The distance between two layers.
    pub fn step(&self) -> f64 {
        self.depths.frame().cell
    }

    pub fn depth(&self, p: DVec3) -> f64 {
        self.depth_local(self.axes.local(p))
    }

    /// The nodes beside `x` (in steps) on an axis of `n`, and the way
    /// between them.
    fn beside(x: f64, n: usize) -> (usize, usize, f64) {
        let last = (n - 1) as f64;
        let x = x.clamp(0.0, last);
        let low = x.floor().min((last - 1.0).max(0.0));
        let i = low as usize;
        (i, (i + 1).min(n - 1), x - low)
    }

    /// [`Self::depth`] of a place in the axes of the fill.
    pub(super) fn depth_local(&self, q: DVec3) -> f64 {
        let frame = self.depths.frame();
        let at = frame.local(q);
        let [i, j, k] = [0, 1, 2].map(|a| Outline::beside(at[a], frame.dims[a]));
        let flat = |k: usize| {
            let v = |i: usize, j: usize| f64::from(self.depths.get([i, j, k]));
            let row = |j: usize| v(i.0, j) + (v(i.1, j) - v(i.0, j)) * i.2;
            row(j.0) + (row(j.1) - row(j.0)) * j.2
        };
        let (a, b) = (flat(k.0), flat(k.1));
        // Where the outline jumps from one layer to the next, as on a step,
        // a mean would tell of an outline that is not there.
        if (a > 0.0) != (b > 0.0) {
            return a.max(b);
        }
        if (a - b).abs() > 2.0 * frame.cell {
            return if k.2 < 0.5 { a } else { b };
        }
        a + (b - a) * k.2
    }

    /// The least and most depth in a box of the axes of the fill.
    pub(super) fn depths(&self, lo: DVec3, hi: DVec3) -> [f64; 2] {
        let frame = self.depths.frame();
        let (a, b) = (frame.local(lo), frame.local(hi));
        let from = [0, 1, 2].map(|x| Outline::beside(a[x], frame.dims[x]).0);
        let to = [0, 1, 2].map(|x| Outline::beside(b[x], frame.dims[x]).1);
        self.range.over(from, to).map(f64::from)
    }
}

/// The depths of the nodes of layer `k`.
fn layer(frame: &Frame, k: usize, skip: bool, value: &dyn Fn(DVec3) -> f64) -> Vec<f32> {
    let [nx, ny, _] = frame.dims;
    let step = frame.cell;
    let mut own = vec![0.0; nx * ny];
    for j in 0..ny {
        let mut i = 0;
        while i < nx {
            let v = value(frame.centre([i, j, k]));
            own[i + nx * j] = v;
            i += 1;
            // No outline passes within a step of the nodes left out.
            if skip {
                let mut left = v.abs() - step;
                while left > step && i < nx {
                    own[i + nx * j] = left.copysign(v);
                    left -= step;
                    i += 1;
                }
            }
        }
    }
    let inside = |i: usize, j: usize| own[i + nx * j] < 0.0;
    // The share of a step to the outline between two nodes.
    let share = |a: f64, b: f64| {
        let t = a / (a - b);
        if t.is_finite() {
            t.clamp(0.0, 1.0)
        } else {
            0.5
        }
    };
    const FAR: DVec2 = DVec2::splat(f64::INFINITY);
    // The nearest point of the outline, from the node, in steps.
    let mut foot = vec![FAR; nx * ny];
    for j in 0..ny {
        for i in 0..nx {
            let v = own[i + nx * j];
            // The nearer crossing along an axis, with its direction.
            let along = |low: Option<f64>, high: Option<f64>| -> Option<f64> {
                let cross = |w: Option<f64>, sign: f64| {
                    let w = w.filter(|w| (*w < 0.0) != (v < 0.0))?;
                    Some(sign * share(v, w))
                };
                match (cross(low, -1.0), cross(high, 1.0)) {
                    (Some(a), Some(b)) => Some(if a.abs() <= b.abs() { a } else { b }),
                    (a, b) => a.or(b),
                }
            };
            let at = |i: usize, j: usize| own[i + nx * j];
            let x = along(
                (i > 0).then(|| at(i - 1, j)),
                (i + 1 < nx).then(|| at(i + 1, j)),
            );
            let y = along(
                (j > 0).then(|| at(i, j - 1)),
                (j + 1 < ny).then(|| at(i, j + 1)),
            );
            foot[i + nx * j] = match (x, y) {
                (Some(x), Some(y)) if x != 0.0 && y != 0.0 => {
                    // On the line through both crossings.
                    let whole = x * x + y * y;
                    DVec2::new(x * y * y / whole, y * x * x / whole)
                }
                (Some(_), Some(_)) => DVec2::ZERO,
                (Some(x), None) => DVec2::new(x, 0.0),
                (None, Some(y)) => DVec2::new(0.0, y),
                (None, None) => FAR,
            };
        }
    }
    hand_on(&mut foot, nx, ny);
    (0..nx * ny)
        .map(|n| {
            let far = foot[n].length() * step;
            match (far.is_finite(), inside(n % nx, n / nx)) {
                (true, true) => far as f32,
                (true, false) => -far as f32,
                (false, _) => NONE,
            }
        })
        .collect()
}

/// Every node takes the point of a neighbour that is nearer than its own, in
/// passes from all four corners.
fn hand_on(foot: &mut [DVec2], nx: usize, ny: usize) {
    for pass in 0..8 {
        let (right, up) = (pass % 2 == 0, pass / 2 % 2 == 0);
        for row in 0..ny {
            let j = if up { row } else { ny - 1 - row };
            for column in 0..nx {
                let i = if right { column } else { nx - 1 - column };
                let mut best = foot[i + nx * j];
                for (dx, dy) in [(1, 0), (0, 1), (1, 1), (-1, 1)] {
                    let dx = if right { -dx } else { dx };
                    let dy = if up { -dy } else { dy };
                    let (Some(x), Some(y)) = (i.checked_add_signed(dx), j.checked_add_signed(dy))
                    else {
                        continue;
                    };
                    if x >= nx || y >= ny {
                        continue;
                    }
                    let own = foot[x + nx * y] + DVec2::new(dx as f64, dy as f64);
                    if own.length_squared() < best.length_squared() {
                        best = own;
                    }
                }
                foot[i + nx * j] = best;
            }
        }
    }
}
