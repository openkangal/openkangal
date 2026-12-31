// SPDX-License-Identifier: AGPL-3.0-or-later
//! The surface as a plane in every cell that holds both fluids. Of a few directions the one
//! is taken whose plane, drawn on into the neighbours, tells best how much liquid is there,
//! and it is turned as long as that gets better (Pilliod and Puckett 2004). A level surface is
//! met exactly on any cells.

use super::boxes::Boxes;
use super::plane::{part_behind, plane_at};
use crate::parallel;
use crate::scheme::Cells;
use glam::DVec3;

/// Less than this of a fluid makes no surface in a cell.
pub(super) const NONE: f64 = 1e-6;
/// Neighbours told so well need no better plane.
const EXACT: f64 = 1e-16;
/// A plane is turned at most so often, and only while each round takes so much off.
const TURNS: usize = 24;
const WORTH: f64 = 0.97;
/// Operations for a cell, in the mean: few have a plane.
const WORK: usize = 400;

/// The surface in a cell.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Plane {
    /// Unit, out of the liquid.
    pub normal: DVec3,
    /// From the middle of the cell to the plane.
    pub ahead: f64,
}

impl Plane {
    /// How far a point lies before the surface, from the middle of the cell; negative in the
    /// liquid.
    pub fn before(&self, from_middle: DVec3) -> f64 {
        from_middle.dot(self.normal) - self.ahead
    }
}

/// `up`: against the weight, or none.
pub(super) fn planes(
    cells: &Cells,
    boxes: &Boxes,
    share: &[f64],
    up: Option<DVec3>,
) -> Vec<Option<Plane>> {
    let smooth = smoothed(cells, share);
    parallel::collect(cells.count(), WORK, |c| {
        if !(share[c] > NONE && share[c] < 1.0 - NONE) {
            return None;
        }
        let fit = Fit {
            cells,
            boxes,
            share,
            cell: c,
        };
        let down = -slope(cells, &smooth, c);
        let mut best = (f64::INFINITY, up.unwrap_or(DVec3::Z));
        for n in [up, down.try_normalize()].into_iter().flatten() {
            let off = fit.off(n);
            if off < best.0 {
                best = (off, n);
            }
        }
        let normal = fit.turned(best);
        Some(Plane {
            normal,
            ahead: plane_at(normal, boxes.size[c], share[c]),
        })
    })
}

/// Half of each cell, half of its neighbours.
fn smoothed(cells: &Cells, share: &[f64]) -> Vec<f64> {
    parallel::collect(cells.count(), 60, |c| {
        let (mut sum, mut all) = (0.0, 0.0);
        for (f, second) in cells.skin.faces(c) {
            let face = &cells.faces[f];
            let other = if second { face.from } else { face.to } as usize;
            sum += cells.face[f].size * share[other];
            all += cells.face[f].size;
        }
        0.5 * share[c] + 0.5 * if all > 0.0 { sum / all } else { share[c] }
    })
}

/// The change of a value over a cell, by Gauss; at walls it goes on as it is.
fn slope(cells: &Cells, v: &[f64], c: usize) -> DVec3 {
    let mut out = DVec3::ZERO;
    for (f, second) in cells.skin.faces(c) {
        let face = &cells.faces[f];
        let (other, area) = match second {
            true => (face.from, -face.area),
            false => (face.to, face.area),
        };
        out += area * (v[other as usize] - v[c]);
    }
    out / cells.volume[c]
}

struct Fit<'a> {
    cells: &'a Cells<'a>,
    boxes: &'a Boxes,
    share: &'a [f64],
    cell: usize,
}

impl Fit<'_> {
    /// How badly the neighbours are told by the plane with this normal.
    fn off(&self, normal: DVec3) -> f64 {
        let c = self.cell;
        let ahead = plane_at(normal, self.boxes.size[c], self.share[c]);
        let (mut sum, mut all) = (0.0, 0.0);
        for (f, second) in self.cells.skin.faces(c) {
            let face = &self.cells.faces[f];
            let (other, step) = match second {
                true => (face.from as usize, -face.step()),
                false => (face.to as usize, face.step()),
            };
            let told = part_behind(normal, self.boxes.size[other], ahead - step.dot(normal));
            let size = self.cells.face[f].size;
            sum += size * (told - self.share[other]).powi(2);
            all += size;
        }
        if all > 0.0 {
            sum / all
        } else {
            0.0
        }
    }

    fn turned(&self, (mut off, mut normal): (f64, DVec3)) -> DVec3 {
        let mut by = 0.2;
        for _ in 0..TURNS {
            if by < 0.005 || off < EXACT {
                break;
            }
            let (a, b) = normal.any_orthonormal_pair();
            // Not worth a round when it hardly gets better.
            let enough = WORTH * off;
            let mut better = None;
            for way in [a, -a, b, -b] {
                let n = (normal + way * by).normalize();
                let now = self.off(n);
                if now < off.min(enough) {
                    (off, better) = (now, Some(n));
                }
            }
            match better {
                Some(n) => normal = n,
                None => by *= 0.4,
            }
        }
        normal
    }
}
