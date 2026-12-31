// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tangency healing (docs/design/gsd-depth.md §4): edges two faces meet at
//! under a small angle are made tangent by bending the free-form faces beside
//! them.
//!
//! Along an edge both faces take one tangent plane: that of the face that
//! cannot bend (a plane, a cylinder, a trimmed or a frozen face), else the
//! mean of the two. A face bends by `δ·t(1-t/w)³`, `t` the parameter across
//! it: its side stays where it is, only the slope there changes, and `w`
//! keeps the bulge under [`MOST_MOVED`]. Where a cross edge at the end of the
//! healed edge is held by a face that does not bend along, or is smoothed itself, the bend
//! fades out and the angle left there is reported.

use super::Freedom;
use crate::brep::{EdgeId, FaceId, Solid};
use crate::bspline::{BsplineSurface, PatchSide};
use crate::check::check_sheet;
use crate::curve::Curve;
use crate::gsd_surface::{node_grid, nodes};
use crate::sew::snap::{nearest_on, patch_sides};
use crate::surface::Surface;
use crate::tol;
use glam::{DVec2, DVec3};
use std::collections::BTreeMap;
use std::sync::Arc;

/// No point of a face moves by more than this (mm).
pub const MOST_MOVED: f64 = crate::sew::MAX_MERGE_DISTANCE;

/// The largest value of `t(1-t)³`.
const BULGE: f64 = 27.0 / 256.0;

/// The share of an edge over which a bend fades out at a held end.
const FADE: f64 = 0.1;

/// Samples along an edge.
const SAMPLES: usize = 48;

/// How close a bent face is fitted, and the most nodes tried per direction.
const FIT: f64 = 1e-5;
const MOST_NODES: usize = 400;

/// The largest angle between the tangent planes of the two faces of `e`
/// (none for a free edge or a seam).
pub(super) fn sharpness(s: &Solid, e: EdgeId) -> Option<f64> {
    let [f, g] = s.edge_faces(e)[..] else {
        return None;
    };
    let edge = &s.edges[e];
    (0..=SAMPLES)
        .map(|k| {
            let p = edge.eval(edge.t0 + (edge.t1 - edge.t0) * k as f64 / SAMPLES as f64);
            normal(s, f, p).angle_between(normal(s, g, p))
        })
        .max_by(f64::total_cmp)
}

fn normal(s: &Solid, f: FaceId, p: DVec3) -> DVec3 {
    let face = &s.faces[f];
    face.normal(face.surface.project(p)).normalize_or_zero()
}

/// One face's bend along one of its sides.
struct Bend {
    side: PatchSide,
    /// The part of the side the edge covers, in the parameter along it.
    along: [f64; 2],
    /// The width of the bend across, in parameter.
    width: f64,
    /// Does the bend fade out at the two ends?
    held: [bool; 2],
    edge: EdgeId,
}

/// A face that can bend.
struct Patch {
    surface: BsplineSurface,
    sides: BTreeMap<EdgeId, PatchSide>,
    bends: Vec<Bend>,
}

/// `s` with the faces beside the edges `edges` bent to meet tangent, or
/// `None` when nothing could be bent into a valid sheet.
pub(super) fn smoothed(s: &Solid, edges: &[EdgeId], freedom: &Freedom) -> Option<Solid> {
    let mut patches: BTreeMap<FaceId, Patch> = BTreeMap::new();
    for &e in edges {
        for f in s.edge_faces(e) {
            if patches.contains_key(&f) || freedom.frozen.get(f) == Some(&true) {
                continue;
            }
            let (Some(sides), Surface::Bspline(b)) = (patch_sides(s, f), &s.faces[f].surface)
            else {
                continue;
            };
            patches.insert(
                f,
                Patch {
                    surface: (**b).clone(),
                    sides,
                    bends: Vec::new(),
                },
            );
        }
    }
    let bendable: Vec<FaceId> = patches.keys().copied().collect();
    // The tangent plane at `p` both faces of `e` are to have.
    let plane = |e: EdgeId, p: DVec3| -> DVec3 {
        let both = s.edge_faces(e);
        let fixed: Vec<DVec3> = both
            .iter()
            .filter(|f| !bendable.contains(f))
            .map(|&f| normal(s, f, p))
            .collect();
        match fixed[..] {
            [n] => n,
            _ => both
                .iter()
                .map(|&f| normal(s, f, p))
                .sum::<DVec3>()
                .normalize_or_zero(),
        }
    };
    for &e in edges {
        for f in s.edge_faces(e) {
            let Some(patch) = patches.get(&f) else {
                continue;
            };
            let bend = bend_of(s, e, f, patch, edges, &plane)?;
            if let Some(p) = patches.get_mut(&f) {
                p.bends.push(bend);
            }
        }
    }
    let mut out = s.clone();
    let mut done: Vec<EdgeId> = Vec::new();
    for (&f, patch) in &patches {
        let bent = bent(patch, &plane)?;
        // Edges that stay, or that a neighbour has moved already, are kept;
        // the others go with this face.
        let moving = |e: EdgeId| {
            !edges.contains(&e)
                && patch.bends.iter().any(|b| {
                    (0..2).any(|k| !b.held[k] && touches(s, b.edge, e))
                        && patch.sides.get(&e).is_some_and(|x| x.dir != b.side.dir)
                })
        };
        let mut surface = bent;
        for end in [false, true] {
            for dir in 0..2 {
                let side = PatchSide { dir, end };
                let on: Vec<EdgeId> = patch
                    .sides
                    .iter()
                    .filter(|(_, x)| **x == side)
                    .map(|(e, _)| *e)
                    .collect();
                if on.iter().any(|&e| moving(e) && !done.contains(&e)) {
                    continue;
                }
                let target = |p: DVec3| {
                    on.iter()
                        .map(|&e| nearest_on(&out.edges[e], p))
                        .min_by(|a, b| a.distance(p).total_cmp(&b.distance(p)))
                        .unwrap_or(p)
                };
                surface = surface.snap_side(side, &target)?.surface;
            }
        }
        for (&e, side) in &patch.sides {
            if !moving(e) || done.contains(&e) {
                continue;
            }
            let at = surface.domain()[side.dir][usize::from(side.end)];
            let iso = surface.iso(side.dir, at).ok()?;
            let old = &s.edges[e];
            let place = |t: f64| patch.surface.project(old.eval(t))[1 - side.dir];
            let (a, b) = (place(old.t0), place(old.t1));
            let curve = Curve::Bspline(Arc::new(iso));
            let (curve, range) = if a < b {
                (curve, [a, b])
            } else {
                curve.reversed_over([b, a])
            };
            let edge = &mut out.edges[e];
            (edge.curve, edge.t0, edge.t1) = (curve, range[0], range[1]);
            done.push(e);
        }
        out.faces[f].surface = Surface::Bspline(Arc::new(surface));
    }
    (check_sheet(&out) == Ok(())).then_some(out)
}

/// Do two edges share a vertex?
fn touches(s: &Solid, a: EdgeId, b: EdgeId) -> bool {
    let (a, b) = (&s.edges[a], &s.edges[b]);
    [a.start, a.end]
        .iter()
        .any(|v| *v == b.start || *v == b.end)
}

/// How face `f` bends along `e`.
fn bend_of(
    s: &Solid,
    e: EdgeId,
    f: FaceId,
    patch: &Patch,
    edges: &[EdgeId],
    plane: &dyn Fn(EdgeId, DVec3) -> DVec3,
) -> Option<Bend> {
    let side = *patch.sides.get(&e)?;
    let edge = &s.edges[e];
    let b = &patch.surface;
    let place = |v: DVec3| b.project(v)[1 - side.dir];
    let (p, q) = (edge.eval(edge.t0), edge.eval(edge.t1));
    let (mut along, mut ends) = ([place(p), place(q)], [edge.start, edge.end]);
    if along[0] > along[1] {
        along.reverse();
        ends.reverse();
    }
    // An end is free when the cross edge there is a free edge, or is shared
    // with a face bent along an edge that goes on from this one.
    let held = [0, 1].map(|k| {
        let v = ends[k];
        !patch
            .sides
            .iter()
            .filter(|(x, y)| **x != e && y.dir != side.dir)
            .filter(|(x, _)| s.edges[**x].start == v || s.edges[**x].end == v)
            .all(|(&x, _)| {
                // A cross edge smoothed itself keeps its place.
                let other = s.edge_faces(x).into_iter().find(|g| *g != f);
                !edges.contains(&x) && other.is_none_or(|g| {
                    edges.iter().any(|&n| {
                        n != e
                            && n != x
                            && s.edge_faces(n).contains(&g)
                            && (s.edges[n].start == v || s.edges[n].end == v)
                            && patch_sides(s, g).is_some()
                    })
                })
            })
            // A side cut in several edges goes on in the next one.
            && !patch.sides.iter().any(|(&x, y)| {
                x != e && *y == side && edges.contains(&x) && (s.edges[x].start == v || s.edges[x].end == v)
            })
    });
    let d = b.domain()[side.dir];
    let mut most: f64 = 0.0;
    for k in 0..=SAMPLES {
        let x = along[0] + (along[1] - along[0]) * k as f64 / SAMPLES as f64;
        most = most.max(slope(b, side, x, &|p| plane(e, p)).length());
    }
    let width = (d[1] - d[0]).min(MOST_MOVED / (BULGE * most.max(1e-300)));
    Some(Bend {
        side,
        along,
        width,
        held,
        edge: e,
    })
}

/// The change of the derivative inwards at `x` along `side` that lays it
/// into the plane square to `n`.
fn slope(b: &BsplineSurface, side: PatchSide, x: f64, n: &dyn Fn(DVec3) -> DVec3) -> DVec3 {
    let mut uv = DVec2::ZERO;
    uv[side.dir] = b.domain()[side.dir][usize::from(side.end)];
    uv[1 - side.dir] = x;
    let p = b.eval(uv);
    let [du, dv] = b.d1(uv);
    let d = if side.dir == 0 { du } else { dv };
    let d = if side.end { -d } else { d };
    let n = n(p);
    -n * d.dot(n)
}

/// The patch with its bends, fitted over its own knots.
fn bent(patch: &Patch, plane: &dyn Fn(EdgeId, DVec3) -> DVec3) -> Option<BsplineSurface> {
    use crate::gsd_surface::smooth_step as step;
    let b = &patch.surface;
    let dom = b.domain();
    // The slopes are asked for once per place along a side.
    let seen = std::cell::RefCell::new(BTreeMap::<(usize, u64), DVec3>::new());
    let change = |k: usize, bend: &Bend, x: f64| -> DVec3 {
        *seen
            .borrow_mut()
            .entry((k, x.to_bits()))
            .or_insert_with(|| {
                let [a, c] = bend.along;
                let share = (x - a) / (c - a);
                let mut fade = 1.0;
                if bend.held[0] {
                    fade *= step(share / FADE);
                }
                if bend.held[1] {
                    fade *= step((1.0 - share) / FADE);
                }
                slope(b, bend.side, x, &|p| plane(bend.edge, p)) * fade
            })
    };
    let at = |u: f64, v: f64| -> DVec3 {
        let uv = DVec2::new(u, v);
        let mut p = b.eval(uv);
        for (k, bend) in patch.bends.iter().enumerate() {
            let x = uv[1 - bend.side.dir];
            let t = (uv[bend.side.dir] - dom[bend.side.dir][usize::from(bend.side.end)]).abs();
            let eps = tol::PARAM * (bend.along[1] - bend.along[0]);
            if t >= bend.width || x < bend.along[0] - eps || x > bend.along[1] + eps {
                continue;
            }
            p += change(k, bend, x) * (t * (1.0 - t / bend.width).powi(3));
        }
        p
    };
    let breaks = |dir: usize| -> Vec<f64> {
        let [a, c] = dom[dir];
        let mut out: Vec<f64> = b
            .knots(dir)
            .iter()
            .copied()
            .filter(|k| *k > a && *k < c)
            .collect();
        for bend in &patch.bends {
            if bend.side.dir == dir {
                out.push(if bend.side.end {
                    c - bend.width
                } else {
                    a + bend.width
                });
            } else {
                let l = bend.along[1] - bend.along[0];
                out.extend(bend.along);
                if bend.held[0] {
                    out.push(bend.along[0] + FADE * l);
                }
                if bend.held[1] {
                    out.push(bend.along[1] - FADE * l);
                }
            }
        }
        let least = 1e-3 * (c - a);
        out.retain(|k| *k > a + least && *k < c - least);
        out.sort_by(f64::total_cmp);
        out.dedup_by(|x, y| (*x - *y).abs() < least);
        out.insert(0, a);
        out.push(c);
        out
    };
    let (bu, bv) = (breaks(0), breaks(1));
    let mut n = if bu.len().max(bv.len()) > 12 { 1 } else { 4 };
    loop {
        let (us, vs) = (nodes(&bu, n), nodes(&bv, n));
        let made = node_grid(&at, &us, &vs).ok()?;
        let middles = |x: &[f64]| -> Vec<f64> {
            let step = (x.len() / 40).max(1);
            x.windows(2)
                .step_by(step)
                .map(|w| 0.5 * (w[0] + w[1]))
                .collect()
        };
        let (mu, mv) = (middles(&us), middles(&vs));
        let left = mu
            .iter()
            .flat_map(|&u| mv.iter().map(move |&v| (u, v)))
            .map(|(u, v)| made.eval(DVec2::new(u, v)).distance(at(u, v)))
            .fold(0.0, f64::max);
        if left <= FIT {
            return Some(made);
        }
        if 2 * us.len().max(vs.len()) > MOST_NODES {
            return None;
        }
        n *= 2;
    }
}
