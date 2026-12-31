// SPDX-License-Identifier: AGPL-3.0-or-later
//! What of a body, given by the triangles of its surface, goes all the way
//! round its axis, and how much its mass pulls outwards.

use std::f64::consts::{PI, TAU};
use std::fmt;

/// Half planes through the axis the body is cut with. Even around it, but
/// not where drawn things lie: no whole degrees.
const CUTS: usize = 720;
const FIRST: f64 = 0.001_234_5;
/// Rings from the innermost to the outermost radius.
const RINGS: usize = 400;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Section {
    /// The area that is there at every angle, on one side of the axis, mm²; 0
    /// when nothing goes all the way round.
    pub ring: f64,
    /// `∫ r dV`, mm⁴.
    pub moment: f64,
    /// mm³.
    pub volume: f64,
    /// The smallest and the largest radius, mm.
    pub radii: [f64; 2],
}

/// The surface has no inside, or a hole.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OpenSurface;

impl fmt::Display for OpenSurface {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("its surface is not closed")
    }
}

impl std::error::Error for OpenSurface {}

impl Section {
    /// Of the body whose surface `triangles` make, turned outwards; the axis
    /// is z.
    pub fn of(nodes: &[[f64; 3]], triangles: &[[u32; 3]]) -> Result<Section, OpenSurface> {
        let corners = |t: &[u32; 3]| t.map(|i| nodes[i as usize]);
        let (mut moment, mut volume, mut largest) = (0.0, 0.0, 0.0f64);
        for t in triangles.iter().map(corners) {
            let own = by_surface(&t);
            volume += own.0;
            moment += own.1;
            let out = t.iter().map(|p| p[0].hypot(p[1]));
            largest = out.fold(largest, f64::max);
        }
        if volume.is_nan() || volume <= 0.0 || largest <= 0.0 {
            return Err(OpenSurface);
        }
        let smallest = triangles.iter().map(|t| nearest(&corners(t)));
        let smallest = smallest.fold(largest, f64::min);
        let slices = slices(triangles.iter().map(corners));
        let ring = ring(&slices, smallest, largest)?;
        Ok(Section {
            ring,
            moment,
            volume,
            radii: [smallest, largest],
        })
    }
}

/// The parts of volume and of `∫ r dV` a triangle has: the flow of `p / 3`
/// and of `r (x, y, 0) / 3` through it.
fn by_surface(t: &[[f64; 3]; 3]) -> (f64, f64) {
    let side = |i: usize| std::array::from_fn::<f64, 3, _>(|k| t[i][k] - t[0][k]);
    let (u, v) = (side(1), side(2));
    // Twice the area, along the normal.
    let n = [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ];
    let volume = (0..3).map(|k| t[0][k] * n[k]).sum::<f64>() / 6.0;
    // The middles of the sides are right up to squares.
    let flow = |i: usize| {
        let j = (i + 1) % 3;
        let (x, y) = (0.5 * (t[i][0] + t[j][0]), 0.5 * (t[i][1] + t[j][1]));
        x.hypot(y) * (x * n[0] + y * n[1])
    };
    (volume, (0..3).map(flow).sum::<f64>() / 18.0)
}

/// How near the axis a triangle comes, seen along it.
fn nearest(t: &[[f64; 3]; 3]) -> f64 {
    let cross = |i: usize| {
        let j = (i + 1) % 3;
        t[i][0] * t[j][1] - t[i][1] * t[j][0]
    };
    let turns: [f64; 3] = std::array::from_fn(cross);
    let around = turns.iter().all(|c| *c > 0.0) || turns.iter().all(|c| *c < 0.0);
    if around {
        return 0.0;
    }
    let to_side = |i: usize| {
        let (a, b) = (t[i], t[(i + 1) % 3]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let long = dx * dx + dy * dy;
        let on = match long > 0.0 {
            true => (-(a[0] * dx + a[1] * dy) / long).clamp(0.0, 1.0),
            false => 0.0,
        };
        (a[0] + on * dx).hypot(a[1] + on * dy)
    };
    (0..3).map(to_side).fold(f64::INFINITY, f64::min)
}

/// A line of the outline of a cut: `[r, z]` at both ends.
type Edge = [[f64; 2]; 2];

/// The outline of the body in each half plane through the axis.
fn slices(triangles: impl Iterator<Item = [[f64; 3]; 3]>) -> Vec<Vec<Edge>> {
    let mut out = vec![Vec::new(); CUTS];
    let step = TAU / CUTS as f64;
    for t in triangles {
        let angles = t.map(|p| p[1].atan2(p[0]));
        // Angles counted from the first corner: a triangle spans less than
        // half a turn, or the axis goes through it.
        let from_first = angles.map(|a| {
            let d = (a - angles[0]).rem_euclid(TAU);
            if d > PI {
                d - TAU
            } else {
                d
            }
        });
        let low = from_first.iter().copied().fold(f64::INFINITY, f64::min);
        let high = from_first.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let all = high - low >= PI || nearest(&t) < 1e-9;
        let place = |a: f64| (angles[0] + a - FIRST) / step;
        let (first, last) = match all {
            true => (0, CUTS as i64 - 1),
            false => (place(low).ceil() as i64, place(high).floor() as i64),
        };
        for n in first..=last {
            let cut = n.rem_euclid(CUTS as i64) as usize;
            if let Some(edge) = cut_at(&t, FIRST + cut as f64 * step) {
                out[cut].push(edge);
            }
        }
    }
    out
}

/// Where the half plane at `angle` cuts a triangle.
fn cut_at(t: &[[f64; 3]; 3], angle: f64) -> Option<Edge> {
    let (sin, cos) = angle.sin_cos();
    let seen = t.map(|p| {
        let out = p[0] * cos + p[1] * sin;
        let beside = p[1] * cos - p[0] * sin;
        (beside, [out, p[2]])
    });
    let mut ends = Vec::with_capacity(2);
    for i in 0..3 {
        let (a, b) = (seen[i], seen[(i + 1) % 3]);
        if (a.0 > 0.0) != (b.0 > 0.0) {
            let on = a.0 / (a.0 - b.0);
            ends.push([0, 1].map(|k| a.1[k] + on * (b.1[k] - a.1[k])));
        }
    }
    let [a, b] = <[[f64; 2]; 2]>::try_from(ends).ok()?;
    // Behind the axis it belongs to the opposite half plane.
    if a[0] <= 0.0 && b[0] <= 0.0 {
        return None;
    }
    Some([a, b])
}

/// The area every cut has in common.
fn ring(slices: &[Vec<Edge>], smallest: f64, largest: f64) -> Result<f64, OpenSurface> {
    let wide = (largest - smallest) / RINGS as f64;
    let mut area = 0.0;
    let mut whole = false;
    for i in 0..RINGS {
        let r = smallest + (i as f64 + 0.5) * wide;
        let mut common: Option<Vec<[f64; 2]>> = None;
        for slice in slices {
            // A line that is only touched is left to the other cuts.
            let Some(own) = inside(slice, r) else {
                continue;
            };
            whole = true;
            common = Some(match common {
                Some(c) => both(&c, &own),
                None => own,
            });
            if common.as_ref().is_some_and(Vec::is_empty) {
                break;
            }
        }
        let high = common.iter().flatten().map(|[a, b]| b - a).sum::<f64>();
        area += high * wide;
    }
    match whole {
        true => Ok(area),
        false => Err(OpenSurface),
    }
}

/// The pieces of the line at radius `r` that lie inside an outline; `None`
/// when the outline is crossed an odd number of times.
fn inside(slice: &[Edge], r: f64) -> Option<Vec<[f64; 2]>> {
    let crossing = |[a, b]: &Edge| {
        let crosses = (a[0] > r) != (b[0] > r);
        crosses.then(|| a[1] + (r - a[0]) / (b[0] - a[0]) * (b[1] - a[1]))
    };
    let mut at: Vec<f64> = slice.iter().filter_map(crossing).collect();
    at.sort_by(f64::total_cmp);
    (at.len() % 2 == 0).then(|| at.chunks_exact(2).map(|p| [p[0], p[1]]).collect())
}

/// What lies in pieces of both lists.
fn both(a: &[[f64; 2]], b: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let mut out = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        let piece = [a[i][0].max(b[j][0]), a[i][1].min(b[j][1])];
        if piece[1] > piece[0] {
            out.push(piece);
        }
        if a[i][1] < b[j][1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    out
}
