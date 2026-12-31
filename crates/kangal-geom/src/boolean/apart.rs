// SPDX-License-Identifier: AGPL-3.0-or-later
//! Free-form faces of one shell that plainly do not cross, found from their
//! triangles (docs/design/booleans.md §9).
//!
//! Intersecting two free-form surfaces takes long where they are tangent
//! (a round running out into the face beside it): the curve found there is
//! their shared edge, or noise around it. Faces that cross lie one over the
//! other near the crossing, and one passes from one side of the other to
//! its other side. Where the triangles come near each other, points of each
//! face are looked at: those with their foot inside the other face must all
//! be on one side of it, clear of it. Then the faces only pass each other
//! and need no intersection. Anything else is left to the intersection.

use super::chart::{FaceChart, Where};
use crate::bspline::BsplineSurface;
use crate::bvh::Bvh;
use crate::parallel::map_if;
use crate::surface::Surface;
use crate::tess::Triangles;
use crate::tol;
use glam::{DVec2, DVec3};

/// Places in a triangle that are looked at (barycentric): its middle and
/// towards its corners.
const PLACES: [[f64; 3]; 4] = [
    [1.0 / 3.0, 1.0 / 3.0, 1.0 / 3.0],
    [0.8, 0.1, 0.1],
    [0.1, 0.8, 0.1],
    [0.1, 0.1, 0.8],
];

/// Where a surface is measured against its triangle: the middles of the
/// sides and of the triangle.
const MIDDLES: [[f64; 3]; 4] = [
    [0.5, 0.5, 0.0],
    [0.0, 0.5, 0.5],
    [0.5, 0.0, 0.5],
    [1.0 / 3.0, 1.0 / 3.0, 1.0 / 3.0],
];

/// Fewer triangles than this are not worth a thread.
const FEW: usize = 64;

/// Is intersecting these surfaces costly enough to look first?
pub(super) fn costly(a: &Surface, b: &Surface) -> bool {
    let free = |s: &Surface| matches!(s, Surface::Bspline(_) | Surface::Sweep(_));
    free(a) || free(b)
}

/// A face with its triangles, and the boxes that hold the surface over each.
pub(super) struct Cover<'a> {
    chart: &'a FaceChart,
    tris: &'a Triangles,
    boxes: Vec<(DVec3, DVec3)>,
    tree: Bvh,
}

fn at(t: &[DVec3; 3], w: &[f64; 3]) -> DVec3 {
    t[0] * w[0] + t[1] * w[1] + t[2] * w[2]
}

/// How far `surface` may lie from its triangle `t`, over it.
pub(super) fn margin(surface: &Surface, t: &[DVec3; 3]) -> f64 {
    match surface {
        Surface::Plane(_) => margin_by(t, |p| p),
        _ => margin_by(t, |p| surface.eval(surface.project(p))),
    }
}

/// [`margin`] by `foot`, which gives the surface's point nearest to one.
fn margin_by(t: &[DVec3; 3], mut foot: impl FnMut(DVec3) -> DVec3) -> f64 {
    let sag = MIDDLES
        .iter()
        .map(|w| {
            let p = at(t, w);
            foot(p).distance(p)
        })
        .fold(0.0, f64::max);
    // The middles need not be where the surface stands off most.
    2.0 * sag + 10.0 * tol::LINEAR
}

/// [`margin`] over one of a run of neighbouring triangles, searched from
/// the parameters of the point before (`last`). A search that ends at
/// another place than the nearest only makes the margin larger.
pub(super) fn margin_from(b: &BsplineSurface, t: &[DVec3; 3], last: &mut Option<DVec2>) -> f64 {
    let longest = (0..3)
        .map(|i| t[i].distance(t[(i + 1) % 3]))
        .fold(0.0, f64::max);
    margin_by(t, |p| {
        let near = last
            .and_then(|uv| b.project_from(p, uv, longest))
            .filter(|uv| b.within(*uv, 0.0))
            .unwrap_or_else(|| b.project(p));
        *last = Some(near);
        b.eval(near)
    })
}

/// The parameters of `surface` nearest to `p`, a place in one of its triangles,
/// searched from the parameters of the place before (`last`).
fn foot_near(surface: &Surface, p: DVec3, last: &mut Option<DVec2>) -> DVec2 {
    let near = match (surface, *last) {
        (Surface::Bspline(b), Some(uv)) => b
            .project_from(p, uv, f64::INFINITY)
            .filter(|uv| b.within(*uv, 0.0)),
        _ => None,
    };
    let uv = near.unwrap_or_else(|| surface.project(p));
    *last = Some(uv);
    uv
}

impl<'a> Cover<'a> {
    pub fn new(chart: &'a FaceChart, tris: &'a Triangles) -> Cover<'a> {
        let boxes = map_if(tris.len() > FEW, tris.len(), |i| {
            let t = &tris[i];
            let m = DVec3::splat(match &chart.surface {
                Surface::Bspline(b) => margin_from(b, t, &mut None),
                other => margin(other, t),
            });
            (t[0].min(t[1]).min(t[2]) - m, t[0].max(t[1]).max(t[2]) + m)
        });
        let tree = Bvh::new(&boxes);
        Cover {
            chart,
            tris,
            boxes,
            tree,
        }
    }

    /// Does this face, near the face `b`, lie on one side of it only?
    fn beside(&self, b: &Cover) -> bool {
        let near: Vec<usize> = (0..self.tris.len())
            .filter(|&i| {
                let (lo, hi) = self.boxes[i];
                !b.tree.overlapping(lo, hi).is_empty()
            })
            .collect();
        let (own, other) = (&self.chart.surface, &b.chart.surface);
        // Per triangle, whether points of it stand over `b` on the side of
        // its normal, on the other side, or on it.
        let sides = map_if(near.len() > FEW, near.len(), |k| {
            let mut seen = [false; 3];
            let mut last = None;
            for w in &PLACES {
                let place = foot_near(own, at(&self.tris[near[k]], w), &mut last);
                let p = own.eval(place);
                // The foot itself must be inside: a point beyond the other
                // face's border has its foot on the border, and lies on
                // either side of the normal there.
                let uv = other.project(p);
                if b.chart.contains_at(uv) != Where::In
                    || self.chart.contains_at(place) != Where::In
                {
                    continue;
                }
                let off = p - other.eval(uv);
                let side = match off.length() <= tol::LINEAR {
                    true => 2,
                    false => usize::from(off.dot(other.normal(uv)) < 0.0),
                };
                seen[side] = true;
            }
            seen
        });
        let any = |side: usize| sides.iter().any(|s| s[side]);
        !any(2) && !(any(0) && any(1))
    }
}

/// Whether the faces plainly do not cross. False: they may, intersect them.
pub(super) fn apart(a: &Cover, b: &Cover) -> bool {
    !a.tris.is_empty() && !b.tris.is_empty() && a.beside(b) && b.beside(a)
}
