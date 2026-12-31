// SPDX-License-Identifier: AGPL-3.0-or-later
//! How much of each voxel an expression fills.

use kangal_implicit::eval::{BatchEval, IntervalEval};
use kangal_implicit::Tape;
use kangal_voxel::{threads, Dense, Frame, FrameError};
use std::fmt;

/// Voxels along a block whose bounds are asked first, and samples along a
/// side of a voxel the surface passes.
const BLOCK: usize = 8;
const SAMPLES: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FillError {
    Frame(FrameError),
    Stopped,
}

impl fmt::Display for FillError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FillError::Frame(e) => e.fmt(f),
            FillError::Stopped => write!(f, "stopped"),
        }
    }
}

impl std::error::Error for FillError {}

/// The filled part of every voxel, 0 to 1.
pub fn filled(
    tape: &Tape,
    frame: Frame,
    stopped: &(dyn Fn() -> bool + Sync),
) -> Result<Dense<f32>, FillError> {
    frame.check_dense().map_err(FillError::Frame)?;
    let [nx, ny, nz] = frame.dims;
    let mut values = vec![0f32; frame.len()];
    threads::pieces(&mut values, BLOCK * nx * ny, |slab, out| {
        let k0 = slab * BLOCK;
        let deep = BLOCK.min(nz - k0);
        for j0 in (0..ny).step_by(BLOCK) {
            for i0 in (0..nx).step_by(BLOCK) {
                if stopped() {
                    return;
                }
                let size = [BLOCK.min(nx - i0), BLOCK.min(ny - j0), deep];
                let block = Block {
                    from: [i0, j0, k0],
                    size,
                };
                block.fill(tape, &frame, |[i, j, k], v| {
                    out[i + nx * (j + ny * (k - k0))] = v;
                });
            }
        }
    });
    if stopped() {
        return Err(FillError::Stopped);
    }
    Ok(Dense::new(frame, values))
}

struct Block {
    from: [usize; 3],
    size: [usize; 3],
}

impl Block {
    fn fill(&self, tape: &Tape, frame: &Frame, mut put: impl FnMut([usize; 3], f32)) {
        let half = glam::DVec3::splat(0.5 * frame.cell);
        let last = [0, 1, 2].map(|a| self.from[a] + self.size[a] - 1);
        let mut intervals = IntervalEval::new();
        let bounds = intervals.eval(
            tape,
            frame.centre(self.from) - half,
            frame.centre(last) + half,
        );
        let even = if bounds.hi < 0.0 {
            Some(1.0)
        } else if bounds.lo >= 0.0 {
            Some(0.0)
        } else {
            None
        };
        let short = intervals.simplify(tape);
        let tape = short.as_ref().unwrap_or(tape);
        let mut batch = BatchEval::new();
        let mut own = Vec::new();
        for k in self.from[2]..=last[2] {
            for j in self.from[1]..=last[1] {
                for i in self.from[0]..=last[0] {
                    let part = even.unwrap_or_else(|| {
                        let low = frame.centre([i, j, k]) - half;
                        let cell = intervals.eval(tape, low, low + 2.0 * half);
                        if cell.hi < 0.0 {
                            1.0
                        } else if cell.lo >= 0.0 {
                            0.0
                        } else {
                            sampled(&mut batch, &mut own, tape, low, frame.cell)
                        }
                    });
                    put([i, j, k], part);
                }
            }
        }
    }
}

fn sampled(
    batch: &mut BatchEval,
    own: &mut Vec<f64>,
    tape: &Tape,
    low: glam::DVec3,
    cell: f64,
) -> f32 {
    let step = cell / SAMPLES as f64;
    let points: Vec<glam::DVec3> = (0..SAMPLES.pow(3))
        .map(|n| {
            let at = glam::DVec3::new(
                (n % SAMPLES) as f64,
                (n / SAMPLES % SAMPLES) as f64,
                (n / (SAMPLES * SAMPLES)) as f64,
            );
            low + (at + glam::DVec3::splat(0.5)) * step
        })
        .collect();
    batch.eval(tape, &points, own);
    // Near the surface the value over its slope tells more than the sign,
    // but the slope of a field is not known; the sign will do.
    own.iter().filter(|v| **v < 0.0).count() as f32 / points.len() as f32
}
