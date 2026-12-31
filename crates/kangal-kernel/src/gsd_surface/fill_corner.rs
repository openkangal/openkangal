// SPDX-License-Identifier: AGPL-3.0-or-later
//! The patches that close a corner of a body: a fill whose boundary turns at
//! every joint of its curves ([`super::fill_polygon`]), as bare surfaces with
//! the sides they share (docs/design/fillet-setback.md §3). Unlike
//! [`super::fill_sides`] the net is only as fine as the tangent planes along
//! the boundary need it, since the faces of a part are drawn, cut and checked
//! again and again.

use super::fill_polygon::Polygon;
use super::fill_rim::Rim;
use super::fill_sides::{bilinear, folded, FillSide};
use super::fitted::{nodes, onto};
use super::options::quintic_grid;
use super::{Chain, SurfError};
use crate::bspline::{BsplineSurface, PatchSide};
use crate::tol;
use glam::{DVec2, DVec3};
use std::f64::consts::TAU;

/// Intervals each way of a patch, tried in turn.
const NETS: [usize; 4] = [8, 18, 26, 40];
/// The angle (radians) between the fill and its neighbours a net is refined
/// for, and the largest one that is still a smooth corner.
const FLUSH: f64 = 2e-5;
const SMOOTH: f64 = 2e-3;
/// How far a patch may lie from the boundary (mm).
const NEAR: f64 = 0.1 * tol::LINEAR;
/// Readings along a side of a patch.
const READINGS: usize = 24;

/// The patches of a corner with `n` sides.
///
/// With four sides there is one patch, side `k` of the boundary being its
/// side `v = 0`, `u = 1`, `v = 1` and `u = 0` in turn. Else there is one per
/// corner of the boundary: patch `k` has its origin where side `k` starts,
/// `u` along the first half of side `k` and `v` back along the second half of
/// the side before; all of them end in one middle point, and `u = 1` of patch
/// `k` is `v = 1` of the next.
pub(crate) struct CornerFill {
    pub patches: Vec<BsplineSurface>,
    /// The largest angle (radians) between the fill and a support.
    pub angle: f64,
}

/// Fills `boundary`, every curve of which is a side of its own, with the
/// continuity `sides` ask for.
pub(crate) fn fill_corner(boundary: &Chain, sides: &[FillSide]) -> Result<CornerFill, SurfError> {
    let rim = Rim::new(boundary, sides)?;
    let n = boundary.curves.len();
    if n < 3 {
        return Err(SurfError::FillCorners);
    }
    let all: Vec<usize> = (0..n).collect();
    let polygon = Polygon::new(&rim, &all)?;
    let mut best: Option<CornerFill> = None;
    for (i, net) in NETS.into_iter().enumerate() {
        let last = i + 1 == NETS.len();
        crate::interrupt::stopped();
        let Some(patches) = patches(&polygon, n, net, last.then_some(boundary))? else {
            continue;
        };
        let angle = worst_angle(&patches, &rim, n).max(between_patches(&patches));
        if best.as_ref().is_none_or(|b| angle < b.angle) {
            best = Some(CornerFill { patches, angle });
        }
        if angle <= FLUSH {
            break;
        }
    }
    best.filter(|b| b.angle <= SMOOTH && !b.patches.iter().any(folded))
        .ok_or(SurfError::Degenerate)
}

/// The sides of a patch that lie on the boundary, with the side of the
/// boundary each is on.
fn rims(n: usize, k: usize) -> Vec<(PatchSide, usize)> {
    let side = |dir: usize, end: bool| PatchSide { dir, end };
    if n == 4 {
        return vec![
            (side(1, false), 0),
            (side(0, true), 1),
            (side(1, true), 2),
            (side(0, false), 3),
        ];
    }
    vec![(side(1, false), k), (side(0, false), (k + n - 1) % n)]
}

/// The patches with `net` intervals each way; `None` when they do not keep to
/// the boundary, unless they are to be moved onto it, `boundary`.
fn patches(
    polygon: &Polygon,
    n: usize,
    net: usize,
    boundary: Option<&Chain>,
) -> Result<Option<Vec<BsplineSurface>>, SurfError> {
    let at = graded(net);
    let corners = |k: usize| -> [DVec2; 4] {
        if n == 4 {
            return [0, 1, 2, 3].map(|k| polygon.vertex(k));
        }
        let middle = |k: usize| 0.5 * (polygon.vertex(k) + polygon.vertex(k + 1));
        [polygon.vertex(k), middle(k), DVec2::ZERO, middle(k + n - 1)]
    };
    let count = if n == 4 { 1 } else { n };
    crate::parallel::map(count, |k| {
        let c = corners(k);
        let map = |u: f64, v: f64| polygon.at(bilinear(c, u, v));
        let p = quintic_grid(&map, &at, &at)?;
        if p.points().iter().any(|q| !q.is_finite()) {
            return Err(SurfError::Degenerate);
        }
        let mut made = p;
        for (side, curve) in rims(n, k) {
            if off_boundary(&made, side, &map) <= NEAR {
                continue;
            }
            let Some(boundary) = boundary else {
                return Ok(None);
            };
            made = onto(&made, side, &boundary.curves[curve..=curve]);
        }
        Ok(Some(made))
    })
    .into_iter()
    .collect()
}

/// Nodes from 0 to 1, closer at the ends: at a corner of the boundary the
/// fill's twist changes with the direction, and towards the next patch its
/// slope is read off the last few.
fn graded(net: usize) -> Vec<f64> {
    let grade = |s: f64| s - 0.6 * (TAU * s).sin() / TAU;
    nodes(&[0.0, 1.0], net).into_iter().map(grade).collect()
}

/// The parameters of a place along `side` of `p`, `x` from 0 to 1.
fn along(p: &BsplineSurface, side: PatchSide, x: f64) -> DVec2 {
    let d = p.domain();
    let mut uv = DVec2::ZERO;
    uv[side.dir] = d[side.dir][usize::from(side.end)];
    let run = 1 - side.dir;
    uv[run] = d[run][0] + (d[run][1] - d[run][0]) * x;
    uv
}

/// How far `side` of `p` runs from the fill `map` it was made from.
fn off_boundary(p: &BsplineSurface, side: PatchSide, map: &dyn Fn(f64, f64) -> DVec3) -> f64 {
    let places = 4 * READINGS;
    let off = (0..places).map(|i| {
        let uv = along(p, side, (i as f64 + 0.5) / places as f64);
        p.eval(uv).distance(map(uv.x, uv.y))
    });
    off.fold(0.0, f64::max)
}

/// The largest angle between two patches along the side they share.
fn between_patches(patches: &[BsplineSurface]) -> f64 {
    let side = |dir: usize| PatchSide { dir, end: true };
    let mut worst: f64 = 0.0;
    for (k, p) in patches.iter().enumerate().filter(|_| patches.len() > 1) {
        let q = &patches[(k + 1) % patches.len()];
        for i in 0..READINGS {
            let x = (i as f64 + 0.5) / READINGS as f64;
            let (a, b) = (
                p.normal(along(p, side(0), x)),
                q.normal(along(q, side(1), x)),
            );
            worst = worst.max(a.cross(b).length().atan2(a.dot(b)));
        }
    }
    worst
}

/// The largest angle between the patches and the supports along the
/// boundary.
fn worst_angle(patches: &[BsplineSurface], rim: &Rim<'_>, n: usize) -> f64 {
    let mut worst: f64 = 0.0;
    for (k, p) in patches.iter().enumerate() {
        for (side, curve) in rims(n, k) {
            for i in 0..READINGS {
                let uv = along(p, side, (i as f64 + 0.5) / READINGS as f64);
                let c = &rim.arc.curves[curve];
                let spot = rim.spot_on(curve, c.closest(p.eval(uv)).0);
                if let Some(held) = rim.held(&spot, DVec3::ZERO) {
                    let m = p.normal(uv);
                    let off = held.n.cross(m).length().atan2(held.n.dot(m).abs());
                    worst = worst.max(off);
                }
            }
        }
    }
    worst
}
