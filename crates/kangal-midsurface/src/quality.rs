// SPDX-License-Identifier: AGPL-3.0-or-later
//! How well the cells of a shell mesh are shaped.

use crate::Midsurface;
use glam::DVec3;

/// The shape of one cell with three or four corners.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CellShape {
    /// The smallest and the largest angle, degrees. An inward corner has more
    /// than 180.
    pub angles: [f64; 2],
    /// The longest side over the shortest.
    pub aspect: f64,
    /// How much its two halves are turned against each other, degrees.
    pub warp: f64,
}

/// The shapes of a whole mesh.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeshShape {
    pub quads: usize,
    pub triangles: usize,
    /// The worst of each measure, not all of the same cell.
    pub worst: CellShape,
    /// The mean over the cells of [`CellShape::worth`].
    pub mean: f64,
    /// Cells worth less than 0.3.
    pub poor: usize,
}

/// The shape of a cell given by its corners in order.
pub fn cell_shape(x: &[DVec3]) -> CellShape {
    let n = x.len();
    let normal: DVec3 = (1..n - 1)
        .map(|k| (x[k] - x[0]).cross(x[k + 1] - x[0]))
        .sum();
    let mut out = CellShape {
        angles: [360.0, 0.0],
        aspect: 1.0,
        warp: 0.0,
    };
    let (mut short, mut long) = (f64::INFINITY, 0.0f64);
    for k in 0..n {
        let (next, back) = (x[(k + 1) % n] - x[k], x[(k + n - 1) % n] - x[k]);
        let across = next.cross(back);
        let mut angle = across.length().atan2(next.dot(back)).to_degrees();
        if across.dot(normal) < 0.0 {
            angle = 360.0 - angle;
        }
        out.angles = [out.angles[0].min(angle), out.angles[1].max(angle)];
        short = short.min(next.length());
        long = long.max(next.length());
    }
    out.aspect = long / short;
    if let [a, b, c, d] = x[..] {
        let halves = [[a, b, c, d], [b, c, d, a]].map(|[a, b, c, d]| {
            let one = (b - a).cross(c - a).normalize_or_zero();
            let two = (c - a).cross(d - a).normalize_or_zero();
            one.dot(two).clamp(-1.0, 1.0).acos().to_degrees()
        });
        out.warp = halves[0].max(halves[1]);
    }
    out
}

impl CellShape {
    /// 1 for a square or a triangle with equal sides, 0 when a corner is flat
    /// or closed.
    pub fn worth(&self, corners: usize) -> f64 {
        let best = if corners == 3 { 60.0 } else { 90.0 };
        let [low, high] = self.angles;
        (low / best).min((180.0 - high) / (180.0 - best)).max(0.0)
    }
}

impl Midsurface {
    /// How well the cells are shaped.
    pub fn shape(&self) -> MeshShape {
        let mut out = MeshShape {
            quads: 0,
            triangles: 0,
            worst: CellShape {
                angles: [360.0, 0.0],
                aspect: 1.0,
                warp: 0.0,
            },
            mean: 0.0,
            poor: 0,
        };
        for cell in &self.cells {
            let corners = cell.corners();
            let x: Vec<DVec3> = corners.iter().map(|p| self.points[*p as usize]).collect();
            let own = cell_shape(&x);
            if x.len() == 4 {
                out.quads += 1;
            } else {
                out.triangles += 1;
            }
            let w = &mut out.worst;
            w.angles = [
                w.angles[0].min(own.angles[0]),
                w.angles[1].max(own.angles[1]),
            ];
            w.aspect = w.aspect.max(own.aspect);
            w.warp = w.warp.max(own.warp);
            let worth = own.worth(x.len());
            out.mean += worth / self.cells.len() as f64;
            out.poor += usize::from(worth < 0.3);
        }
        out
    }
}
