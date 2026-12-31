// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where the offset of a sheet cannot follow it (docs/design/
//! gsd-offset-extrapolate-blend.md, "Where an offset folds").
//!
//! With the principal curvatures k (positive where the sheet bends towards
//! its normal) the offset by d stretches the sheet by `1 - d·k` along each
//! principal direction: it folds back where that is not positive. That is the
//! local part only. What has to go is every place whose offset point lies
//! nearer than d to another place of the sheet: beside a fold this is a
//! wider strip than the fold itself, and it is also where two walls that are
//! far apart along the sheet run into each other.
//!
//! The sheet is looked at on a grid inside every face, along its edges and at
//! the most bent place of each face.

use super::analysis::curvatures;
use crate::boolean::chart::{FaceChart, Where};
use crate::brep::{FaceId, Solid};
use glam::{DVec2, DVec3};
use std::sync::Arc;

/// Places each way over a face.
const GRID: usize = 16;
/// Places along an edge.
const ALONG: usize = 8;
/// Halvings of the step that looks for the most bent place of a face.
const HALVINGS: usize = 26;
/// An offset point nearer than the distance less this is in the way (mm).
const NEARER: f64 = 1e-3;
/// Rounds that shrink a ball until nothing of the sheet is inside it.
const ROUNDS: usize = 12;

/// A face an offset cannot follow.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fold {
    pub face: FaceId,
    /// The worst place on it.
    pub at: DVec3,
    /// How far this place can go at most (mm).
    pub reach: f64,
    /// The offset turns back here; else it meets another part of the sheet.
    pub turns_back: bool,
}

/// What an offset by one distance runs into.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Folds {
    /// One entry for each face that cannot be followed, in face order.
    pub faces: Vec<Fold>,
    /// The search was stopped.
    pub stopped: bool,
}

impl Folds {
    /// The largest distance, to the same side, at which none of the places
    /// looked at is in the way.
    pub fn reach(&self) -> Option<f64> {
        self.faces.iter().map(|f| f.reach).min_by(f64::total_cmp)
    }
}

/// A place of the sheet with its normal.
#[derive(Clone, Copy)]
struct Place {
    at: DVec3,
    normal: DVec3,
}

struct Looked {
    chart: Arc<FaceChart>,
    places: Vec<Place>,
    /// A box round the face.
    room: [DVec3; 2],
    /// The least radius to the side of the offset, and where.
    least: Option<(f64, Place)>,
}

/// The faces of `sheet` that an offset by `distance` along the outward
/// normals (negative: against them) cannot follow.
pub fn folds(sheet: &Solid, distance: f64) -> Folds {
    let mut out = Folds::default();
    let far = distance.abs();
    if !far.is_finite() || far <= NEARER {
        return out;
    }
    let side = distance.signum();
    let looked: Vec<Option<Looked>> = (0..sheet.faces.len())
        .map(|f| look(sheet, f, side))
        .collect();
    for (f, own) in looked.iter().enumerate() {
        if crate::interrupt::stopped() {
            out.stopped = true;
            return out;
        }
        let Some(own) = own else { continue };
        let mut worst: Option<Fold> = None;
        let mut take = |fold: Fold| {
            if worst.is_none_or(|w| fold.reach < w.reach) {
                worst = Some(fold);
            }
        };
        if let Some((radius, place)) = own.least.filter(|l| l.0 <= far) {
            take(Fold {
                face: f,
                at: place.at,
                reach: radius,
                turns_back: true,
            });
        }
        for place in &own.places {
            let ball = |r: f64| place.at + place.normal * (side * r);
            let Some(mut other) = nearest(sheet, &looked, ball(far), far - NEARER) else {
                continue;
            };
            // The ball that touches the sheet here shrinks until no other
            // part of the sheet is inside it.
            let mut radius = far;
            for _ in 0..ROUNDS {
                let to = other - place.at;
                let along = to.dot(place.normal * side);
                if along <= 0.0 {
                    break;
                }
                let next = to.length_squared() / (2.0 * along);
                if next.is_nan() || next >= radius {
                    break;
                }
                radius = next;
                match nearest(sheet, &looked, ball(radius), radius - 0.01 * NEARER) {
                    Some(p) => other = p,
                    None => break,
                }
            }
            if radius < far {
                take(Fold {
                    face: f,
                    at: place.at,
                    reach: radius,
                    turns_back: false,
                });
            }
        }
        out.faces.extend(worst);
    }
    out
}

/// The point of the sheet nearest `p`, when it is nearer than `within`.
fn nearest(sheet: &Solid, looked: &[Option<Looked>], p: DVec3, within: f64) -> Option<DVec3> {
    let mut best: Option<(f64, DVec3)> = None;
    let mut offer = |q: DVec3| {
        let d = p.distance(q);
        if d < best.map_or(within, |b| b.0) {
            best = Some((d, q));
        }
    };
    for (face, own) in sheet.faces.iter().zip(looked) {
        let Some(own) = own else { continue };
        if p.clamp(own.room[0], own.room[1]).distance(p) >= within {
            continue;
        }
        let (_, foot) = face.surface.closest(p);
        if foot.is_finite() && own.chart.contains(foot) != Where::Out {
            offer(foot);
            continue;
        }
        for ce in face.loops.iter().flatten() {
            let edge = &sheet.edges[ce.edge];
            offer(edge.eval(edge.curve.project_in(p, edge.t0, edge.t1)));
        }
    }
    best.map(|b| b.1)
}

/// The places of face `f` that are looked at.
fn look(sheet: &Solid, f: FaceId, side: f64) -> Option<Looked> {
    let face = &sheet.faces[f];
    let chart = FaceChart::shared(&sheet.vertices, &sheet.edges, face).ok()?;
    let size = chart.hi - chart.lo;
    let radius = |uv: DVec2| {
        let c = curvatures(&face.surface, uv, face.normal(uv))?;
        let k = if side > 0.0 { c.max } else { -c.min };
        (k.is_finite() && k > 1e-12).then(|| 1.0 / k)
    };
    let place = |uv: DVec2| Place {
        at: face.surface.eval(uv),
        normal: face.normal(uv),
    };
    let mut uvs = Vec::new();
    for i in 0..GRID {
        for j in 0..GRID {
            let share = DVec2::new(i as f64 + 0.5, j as f64 + 0.5) / GRID as f64;
            let uv = chart.lo + size * share;
            if chart.inside_uv(uv) {
                uvs.push(uv);
            }
        }
    }
    let mut places: Vec<Place> = uvs.iter().map(|&uv| place(uv)).collect();
    let mut least: Option<(f64, DVec2)> = (uvs.iter())
        .filter_map(|&uv| radius(uv).map(|r| (r, uv)))
        .min_by(|a, b| a.0.total_cmp(&b.0));
    let mut on_edge: Option<(f64, Place)> = None;
    for ce in face.loops.iter().flatten() {
        let edge = &sheet.edges[ce.edge];
        for k in 0..=ALONG {
            let p = edge.eval(edge.t0 + (edge.t1 - edge.t0) * k as f64 / ALONG as f64);
            let uv = face.surface.project(p);
            let here = Place {
                at: p,
                normal: face.normal(uv),
            };
            if !here.normal.is_finite() {
                continue;
            }
            places.push(here);
            if let Some(r) = radius(uv) {
                if on_edge.is_none_or(|o| r < o.0) {
                    on_edge = Some((r, here));
                }
            }
        }
    }
    // Down to the least radius beside the best place of the grid.
    let mut step = size / GRID as f64;
    for _ in 0..HALVINGS {
        let Some((best, uv)) = least else { break };
        let around = [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)];
        let next = (around.iter())
            .map(|&(a, b)| uv + DVec2::new(a, b) * step)
            .filter(|&to| chart.inside_uv(to))
            .filter_map(|to| radius(to).map(|r| (r, to)))
            .min_by(|a, b| a.0.total_cmp(&b.0));
        match next {
            Some(n) if n.0 < best => least = Some(n),
            _ => step *= 0.5,
        }
    }
    let least = (least.map(|(r, uv)| (r, place(uv))).into_iter())
        .chain(on_edge)
        .min_by(|a, b| a.0.total_cmp(&b.0));
    if let Some((_, at)) = least {
        places.push(at);
    }
    let first = places.first()?.at;
    let (lo, hi) = (places.iter()).fold((first, first), |(lo, hi), p| (lo.min(p.at), hi.max(p.at)));
    // Between the places the face stands out by less than their gaps.
    let room = DVec3::splat(2.0 * hi.distance(lo) / GRID as f64);
    Some(Looked {
        chart,
        places,
        room: [lo - room, hi + room],
        least,
    })
}
