// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where a line or a circle in a plane touches a surface
//! (docs/design/gsd-depth.md §3): the point of the surface in the plane where
//! the line from a point, or the circle of a radius through it, is tangent
//! to the surface's section. Both are two equations in the surface's
//! parameters, started from the cells of a grid over each face where the two
//! change sign.

use super::Frame;
use crate::brep::Solid;
use crate::gsd_ops::face_box;
use crate::surface::Surface;
use crate::tol;
use glam::{DVec2, DVec3};

/// Cells each way over a face.
const CELLS: usize = 32;

/// A face sampled.
struct Sampled {
    surface: Surface,
    grid: [[f64; 2]; 2],
    /// Points and unit normals, `u` first.
    points: Vec<(DVec3, DVec3)>,
}

/// The faces of a tangency surface.
pub(super) struct TangentTo {
    faces: Vec<Sampled>,
}

/// Where the profile touches the surface, and the centre of a circle there.
#[derive(Clone, Copy, Debug)]
pub(super) struct Touch {
    pub at: DVec3,
    pub centre: DVec3,
}

/// The unit normal of the surface's section in the plane of `f`.
fn in_plane(f: &Frame, n: DVec3) -> DVec3 {
    (n - f.t * n.dot(f.t)).normalize_or_zero()
}

impl TangentTo {
    pub fn new(support: &Solid) -> TangentTo {
        let faces = (0..support.faces.len())
            .filter_map(|k| {
                let surface = support.faces[k].surface.clone();
                let grid = face_box(support, k)?;
                let mut points = Vec::with_capacity((CELLS + 1) * (CELLS + 1));
                for i in 0..=CELLS {
                    for j in 0..=CELLS {
                        let uv = place(&grid, i, j);
                        points.push((surface.eval(uv), surface.normal(uv).normalize_or_zero()));
                    }
                }
                Some(Sampled {
                    surface,
                    grid,
                    points,
                })
            })
            .collect();
        TangentTo { faces }
    }

    /// The nearest point where the line from `a` in the plane of `f` touches
    /// the surface, passing it on the side `side`.
    pub fn line(&self, f: &Frame, a: DVec3, side: f64) -> Option<Touch> {
        self.touch(f, a, side, &[1.0], &|p, m, _| ((p - a).dot(m), p))
    }

    /// The same for the circle of radius `r` through `a`.
    pub fn circle(&self, f: &Frame, a: DVec3, r: f64, side: f64) -> Option<Touch> {
        self.touch(f, a, side, &[-1.0, 1.0], &|p, m, out| {
            let o = p + m * (r * out);
            (o.distance(a) - r, o)
        })
    }

    /// `gap(p, m, out)`: how far the profile through `p` (the section's
    /// normal `m` there, the profile on its side `out`, one of `outs`) is
    /// from passing `a`, and the centre.
    fn touch(
        &self,
        f: &Frame,
        a: DVec3,
        side: f64,
        outs: &[f64],
        gap: &dyn Fn(DVec3, DVec3, f64) -> (f64, DVec3),
    ) -> Option<Touch> {
        let mut best: Option<Touch> = None;
        for face in &self.faces {
            let over: Vec<f64> = face.points.iter().map(|x| (x.0 - f.at).dot(f.t)).collect();
            let id = |i: usize, j: usize| i * (CELLS + 1) + j;
            for i in 0..CELLS {
                for j in 0..CELLS {
                    let cell = [id(i, j), id(i + 1, j), id(i, j + 1), id(i + 1, j + 1)];
                    let spans = |g: &dyn Fn(usize) -> f64| {
                        cell.iter().any(|&k| g(k) <= 0.0) && cell.iter().any(|&k| g(k) >= 0.0)
                    };
                    if !spans(&|k| over[k]) {
                        continue;
                    }
                    for &out in outs {
                        let g = |k: usize| {
                            let (p, n) = face.points[k];
                            gap(p, in_plane(f, n), out).0
                        };
                        if !spans(&g) {
                            continue;
                        }
                        let from =
                            0.5 * (place(&face.grid, i, j) + place(&face.grid, i + 1, j + 1));
                        let Some(uv) = face.solve(f, from, out, gap) else {
                            continue;
                        };
                        let p = face.surface.eval(uv);
                        let m = in_plane(f, face.surface.normal(uv).normalize_or_zero());
                        if a.distance(p) <= tol::LINEAR || (p - a).cross(m).dot(f.t) * side <= 0.0 {
                            continue;
                        }
                        if best.is_none_or(|b| a.distance(p) < a.distance(b.at)) {
                            best = Some(Touch {
                                at: p,
                                centre: gap(p, m, out).1,
                            });
                        }
                    }
                }
            }
        }
        best
    }
}

fn place(grid: &[[f64; 2]; 2], i: usize, j: usize) -> DVec2 {
    let at = |[a, b]: [f64; 2], k: usize| a + (b - a) * k as f64 / CELLS as f64;
    DVec2::new(at(grid[0], i), at(grid[1], j))
}

impl Sampled {
    /// Newton from `from`; the answer must stay within two cells.
    fn solve(
        &self,
        f: &Frame,
        from: DVec2,
        out: f64,
        gap: &dyn Fn(DVec3, DVec3, f64) -> (f64, DVec3),
    ) -> Option<DVec2> {
        let cell = DVec2::new(
            (self.grid[0][1] - self.grid[0][0]) / CELLS as f64,
            (self.grid[1][1] - self.grid[1][0]) / CELLS as f64,
        );
        let g = |uv: DVec2| {
            let p = self.surface.eval(uv);
            let m = in_plane(f, self.surface.normal(uv).normalize_or_zero());
            DVec2::new((p - f.at).dot(f.t), gap(p, m, out).0)
        };
        let mut uv = from;
        for _ in 0..30 {
            let v = g(uv);
            if v.length() <= 1e-11 {
                break;
            }
            let h = cell * 1e-4;
            let du = (g(uv + DVec2::X * h.x) - g(uv - DVec2::X * h.x)) / (2.0 * h.x);
            let dv = (g(uv + DVec2::Y * h.y) - g(uv - DVec2::Y * h.y)) / (2.0 * h.y);
            let det = du.perp_dot(dv);
            if det.abs() <= 1e-300 {
                return None;
            }
            let step = DVec2::new(v.perp_dot(dv) / det, du.perp_dot(v) / det);
            let most = (step / cell).abs().max_element();
            uv -= if most > 1.0 { step / most } else { step };
        }
        let near = ((uv - from) / cell).abs().max_element() <= 2.0;
        let inside = uv.x >= self.grid[0][0] - 1e-9
            && uv.x <= self.grid[0][1] + 1e-9
            && uv.y >= self.grid[1][0] - 1e-9
            && uv.y <= self.grid[1][1] + 1e-9;
        (near && inside && g(uv).length() <= 1e-7).then_some(uv)
    }
}
