// SPDX-License-Identifier: AGPL-3.0-or-later
//! A profile that grows or shrinks on its way (docs/design/tubes.md §3): to a
//! given share of its size at the end, or as a second line leads it.

use super::{CenterCurve, SweepError, Track, JOIN};
use crate::profile::{Loop, LoopKind, Region, Seg};
use crate::tol;
use glam::{DMat3, DVec2, DVec3};
use std::sync::Arc;

/// How the size of the profile goes along the center curve, about the point of
/// the curve in its plane.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Grow {
    /// It keeps its size.
    #[default]
    No,
    /// Evenly to this share of its size at the end.
    End(f64),
    /// By the distance to this curve in the plane square to the center curve;
    /// the profile turns to keep looking at it.
    Guide(Arc<CenterCurve>),
}

/// `regions` scaled by `share` about `about`.
pub fn scaled(regions: &[Region], about: DVec2, share: f64) -> Vec<Region> {
    let to = |p: DVec2| about + (p - about) * share;
    let ring = |l: &Loop| Loop {
        points: l.points.iter().map(|p| to(*p)).collect(),
        kind: match l.kind {
            LoopKind::Chain => LoopKind::Chain,
            LoopKind::Circle { center, radius } => LoopKind::Circle {
                center: to(center),
                radius: radius * share,
            },
        },
        src: l.src.clone(),
        segs: l
            .segs
            .iter()
            .map(|s| match s {
                Seg::Line => Seg::Line,
                Seg::Arc {
                    center,
                    radius,
                    ccw,
                } => Seg::Arc {
                    center: to(*center),
                    radius: radius * share,
                    ccw: *ccw,
                },
                Seg::Spline { curve, reversed } => Seg::Spline {
                    curve: Arc::new(curve.map_points(to)),
                    reversed: *reversed,
                },
            })
            .collect(),
    };
    let one = |r: &Region| Region {
        outer: ring(&r.outer),
        holes: r.holes.iter().map(ring).collect(),
    };
    regions.iter().map(one).collect()
}

/// Points of the guide each segment is searched with.
const SEARCH: usize = 512;

/// Writes the sizes into `tracks`, and the frames where a guide turns them.
pub(super) fn sizes(tracks: &mut [Track], grow: &Grow) -> Result<(), SweepError> {
    match grow {
        Grow::No => Ok(()),
        Grow::End(end) => {
            if !(end.is_finite() && *end > tol::PARAM) {
                return Err(SweepError::BadInput("the size at the end"));
            }
            // By the share of the length.
            let mut length = 0.0;
            for t in tracks.iter_mut() {
                for k in 0..t.c.len() {
                    if k > 0 {
                        length += t.c[k].distance(t.c[k - 1]);
                    }
                    t.size[k] = length;
                }
            }
            for size in tracks.iter_mut().flat_map(|t| &mut t.size) {
                *size = 1.0 + (end - 1.0) * *size / length;
            }
            Ok(())
        }
        Grow::Guide(guide) => guided(tracks, guide),
    }
}

fn guided(tracks: &mut [Track], guide: &CenterCurve) -> Result<(), SweepError> {
    // The guide in points: segment, parameter, place.
    let mut points: Vec<(usize, f64, DVec3)> = Vec::new();
    for (i, seg) in guide.segs.iter().enumerate() {
        let [a, b] = seg.domain();
        points.extend((0..=SEARCH).map(|k| {
            let s = a + (b - a) * k as f64 / SEARCH as f64;
            (i, s, seg.eval(s).0)
        }));
    }
    let mut last: Option<DVec3> = None;
    let mut first = None;
    for track in tracks {
        for k in 0..track.c.len() {
            let (c, t) = (track.c[k], track.f[k].z_axis);
            let near = last.unwrap_or(c);
            let g = meet(guide, &points, c, t, near).ok_or(SweepError::GuideMissed)?;
            last = Some(g);
            let out = g - c;
            let far = out.length();
            if far <= JOIN {
                return Err(SweepError::GuideMissed);
            }
            let n = (out - t * out.dot(t)).normalize();
            track.f[k] = DMat3::from_cols(n, t.cross(n), t);
            track.size[k] = far / *first.get_or_insert(far);
        }
    }
    Ok(())
}

/// Where the guide meets the plane through `c` square to `t`: the place nearest
/// to `near`.
fn meet(
    guide: &CenterCurve,
    points: &[(usize, f64, DVec3)],
    c: DVec3,
    t: DVec3,
    near: DVec3,
) -> Option<DVec3> {
    let height = |p: DVec3| (p - c).dot(t);
    let mut best: Option<DVec3> = None;
    let mut take = |p: DVec3| {
        if best.is_none_or(|b| p.distance(near) < b.distance(near)) {
            best = Some(p);
        }
    };
    for w in points.windows(2) {
        let [(i, s0, p0), (j, s1, p1)] = [w[0], w[1]];
        let (h0, h1) = (height(p0), height(p1));
        // The first and the last point of a guide as long as the curve.
        if h0.abs() <= JOIN {
            take(p0);
        }
        if h1.abs() <= JOIN {
            take(p1);
        }
        if i != j || h0 * h1 >= 0.0 {
            continue;
        }
        let (mut lo, mut hi) = (s0, s1);
        for _ in 0..60 {
            let mid = (lo + hi) / 2.0;
            if height(guide.segs[i].eval(mid).0) * h0 > 0.0 {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        take(guide.segs[i].eval((lo + hi) / 2.0).0);
    }
    best
}
