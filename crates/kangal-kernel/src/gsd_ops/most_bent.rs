// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where a body is bent most (docs/design/gsd-offset-extrapolate-blend.md §5,
//! "Curvature Analysis"): the largest principal curvature of its faces and the
//! place of it, found on the surfaces and not on the display mesh, so it is the
//! same however coarse the model is shown.
//!
//! A grid laid out by the pieces of each surface gives places to start from;
//! from the highest ones a search climbs in ever smaller steps, inside the
//! trimmed face. The edges are searched apart, for the most bent place of a
//! trimmed face often lies on one.

use super::analysis::curvatures;
use crate::boolean::chart::FaceChart;
use crate::brep::{Edge, Face, Solid};
use crate::golden::highest;
use crate::surface::Surface;
use glam::{DVec2, DVec3};

/// The most bent place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MostBent {
    pub at: DVec3,
    /// The larger principal curvature there, 1/mm, whichever way it bends.
    pub bend: f64,
}

/// What the search of a body found.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BendSearch {
    /// `None`: nothing is bent.
    pub most: Option<MostBent>,
    /// Faces that bend ever more towards a point without a value (the tip of a
    /// cone): what they have there is not in `most`. A pole only the
    /// parameters fail at (the tip of an egg) has its value.
    pub without_value: usize,
    /// Faces left out because the search had gone on long enough, or that have
    /// more pieces than it looks at.
    pub unread: usize,
}

/// Readings of all faces together: a second or two.
const READINGS: usize = 600_000;
/// Reading at a point of space takes about so many times as long as at
/// parameters.
const AT_POINT: usize = 8;
/// Pieces a direction is cut into at the most, and at the least.
const MOST: usize = 160;
const LEAST: usize = 12;
/// Starts for the climb.
const STARTS: usize = 8;
/// Bends below this are flat (1/mm).
const FLAT: f64 = 1e-12;

/// Searches the faces of `solid`.
pub fn most_bent(solid: &Solid) -> BendSearch {
    let mut out = BendSearch::default();
    let mut left = READINGS;
    for face in &solid.faces {
        if matches!(face.surface, Surface::Plane(_)) {
            continue;
        }
        let Some(found) = of_face(solid, face, &mut left) else {
            out.unread += 1;
            continue;
        };
        out.unread += usize::from(found.is_rough);
        out.without_value += usize::from(found.goes_on);
        if let Some(m) = found.most {
            if out.most.is_none_or(|o| m.bend > o.bend) {
                out.most = Some(m);
            }
        }
    }
    out
}

/// The same of one face, with fewer readings: a reading taken while a face is
/// looked at.
pub fn most_bent_face(solid: &Solid, face: usize) -> BendSearch {
    let mut out = BendSearch::default();
    let Some(face) = solid.faces.get(face) else {
        return out;
    };
    if matches!(face.surface, Surface::Plane(_)) {
        return out;
    }
    match of_face(solid, face, &mut (READINGS / 10)) {
        Some(found) => {
            out.most = found.most;
            out.without_value = usize::from(found.goes_on);
            out.unread = usize::from(found.is_rough);
        }
        None => out.unread = 1,
    }
    out
}

#[derive(Default)]
struct Found {
    most: Option<MostBent>,
    /// It climbs towards a point without a value.
    goes_on: bool,
    is_rough: bool,
}

impl Found {
    fn take(&mut self, at: DVec3, bend: f64) {
        if bend > FLAT && self.most.is_none_or(|m| bend > m.bend) {
            self.most = Some(MostBent { at, bend });
        }
    }
}

/// The larger principal curvature; `None` where the surface has none.
fn bend(face: &Face, uv: DVec2) -> Option<f64> {
    let c = curvatures(&face.surface, uv, face.normal(uv))?;
    Some(c.min.abs().max(c.max.abs())).filter(|k| k.is_finite())
}

/// `None`: `left` readings are not enough.
fn of_face(solid: &Solid, face: &Face, left: &mut usize) -> Option<Found> {
    let mut found = Found::default();
    // These bend alike all over: one place says it.
    if matches!(face.surface, Surface::Cylinder(_) | Surface::Sphere(_)) {
        if let Some(ce) = face.loops.iter().flatten().next() {
            let edge = &solid.edges[ce.edge];
            let at = edge.eval(0.5 * (edge.t0 + edge.t1));
            if let Some(k) = bend(face, face.surface.project(at)) {
                found.take(at, k);
                return Some(found);
            }
        }
    }
    let chart = FaceChart::shared(&solid.vertices, &solid.edges, face).ok()?;
    let (us, rough_u) = places(&face.surface, 0, [chart.lo.x, chart.hi.x]);
    let (vs, rough_v) = places(&face.surface, 1, [chart.lo.y, chart.hi.y]);
    found.is_rough = rough_u || rough_v;
    *left = left.checked_sub(us.len() * vs.len())?;
    let grid: Vec<Vec<Option<f64>>> = (us.iter())
        .map(|&u| vs.iter().map(|&v| bend(face, DVec2::new(u, v))).collect())
        .collect();

    // The starts: places no neighbour is above, the highest first.
    let mut starts = Vec::new();
    for (i, row) in grid.iter().enumerate() {
        for (j, here) in row.iter().enumerate() {
            let Some(here) = *here else {
                continue;
            };
            let beside = |n: usize, len: usize| n.saturating_sub(1)..(n + 2).min(len);
            let mut around =
                beside(i, us.len()).flat_map(|a| beside(j, vs.len()).map(move |b| (a, b)));
            if around.all(|(a, b)| grid[a][b].is_none_or(|k| k <= here)) {
                starts.push((here, DVec2::new(us[i], vs[j])));
            }
        }
    }
    starts.sort_by(|a, b| b.0.total_cmp(&a.0));
    let gap = |places: &[f64]| {
        let widest = places.windows(2).map(|w| w[1] - w[0]);
        widest.fold(0.0, f64::max)
    };
    let step = DVec2::new(gap(&us), gap(&vs));
    let inside = starts.iter().filter(|s| chart.inside_uv(s.1));
    for &(value, uv) in inside.take(STARTS) {
        let (uv, value, blind) = climb(face, &chart, (uv, value), step, left)?;
        let pole = blind.or_else(|| pole_beside(face, &chart, uv));
        match pole {
            None => found.take(face.surface.eval(uv), value),
            Some(pole) => match at_pole(face, &chart, pole, left)? {
                Some(value) => found.take(face.surface.eval(pole), value),
                None => found.goes_on = true,
            },
        }
    }
    for ce in face.loops.iter().flatten() {
        of_edge(face, &solid.edges[ce.edge], &mut found, left)?;
    }
    Some(found)
}

/// The places at which direction `dir` of `surface` is read between `ends`:
/// its pieces, each cut into several. `true`: it has more pieces than are
/// looked at.
fn places(surface: &Surface, dir: usize, ends: [f64; 2]) -> (Vec<f64>, bool) {
    let domain = surface.domain();
    let (breaks, period) = match (surface, dir) {
        (Surface::Bspline(b), _) => (b.breaks(dir), b.period(dir)),
        (Surface::Extrusion(x), 0) => (x.curve.breaks(), x.period()),
        (Surface::Sweep(x), 0) => (x.breaks_in(0.0, x.period()), Some(x.period())),
        (_, 0) => (Vec::new(), domain.u_period),
        _ => (Vec::new(), domain.v_period),
    };
    // A closed surface is mapped where the face lies, over its seam too.
    let turns = period.map_or(vec![0.0], |p| vec![-p, 0.0, p]);
    let mut cuts: Vec<f64> = (turns.iter())
        .flat_map(|t| breaks.iter().map(move |b| b + t))
        .filter(|b| *b > ends[0] && *b < ends[1])
        .chain(ends)
        .collect();
    cuts.sort_by(f64::total_cmp);
    let slim = 1e-9 * (ends[1] - ends[0]);
    cuts.dedup_by(|b, a| *b - *a <= slim);
    let pieces = cuts.len().saturating_sub(1).max(1);
    if pieces > MOST {
        let at = |k: usize| ends[0] + (ends[1] - ends[0]) * k as f64 / MOST as f64;
        return ((0..=MOST).map(at).collect(), true);
    }
    let each = (MOST / pieces).min(3).max(LEAST.div_ceil(pieces));
    let mut out = vec![ends[0]];
    for w in cuts.windows(2) {
        out.extend((1..=each).map(|k| w[0] + (w[1] - w[0]) * k as f64 / each as f64));
    }
    (out, false)
}

/// The steps halve so many times: a peak is found to its last digits, for a
/// value changes by the square of what the place is off.
const HALVINGS: usize = 26;

/// Readings towards a place, each half as far from it as the one before.
const TOWARDS: usize = 6;
/// The first of them, as a part of the way across.
const FROM: f64 = 1.0 / 16.0;
/// Values that agree so far are one.
const ONE: f64 = 1e-3;

/// What `read` comes to at 0, where it has no value itself: the polynomial
/// through its values at ever smaller steps, taken at 0. `None` where it comes
/// to nothing, as at the tip of a cone.
fn limit(read: impl Fn(f64) -> Option<f64>) -> Option<f64> {
    let mut row = (0..TOWARDS)
        .map(|k| read(FROM / f64::from(1 << k)))
        .collect::<Option<Vec<f64>>>()?;
    let mut last = row[TOWARDS - 1];
    for m in 1..TOWARDS {
        let part = f64::from((1 << m) - 1);
        last = row[row.len() - 1];
        row = (row.windows(2))
            .map(|w| w[1] + (w[1] - w[0]) / part)
            .collect();
    }
    let value = row[0];
    ((value - last).abs() <= ONE * value.abs() && value.is_finite()).then_some(value)
}

/// Nearer to a pole than this part of the way across the face, a bend is not
/// read: the round about the pole is so short there that the last digits of the
/// surface make a bend of their own, larger than the true one.
const BESIDE: f64 = 1e-3;

/// The pole `uv` lies that near to.
fn pole_beside(face: &Face, chart: &FaceChart, uv: DVec2) -> Option<DVec2> {
    let size = chart.hi - chart.lo;
    let d = face.surface.d1(uv);
    let long = [d[0].length() * size.x, d[1].length() * size.y];
    (0..2).find_map(|to| {
        if long[1 - to] >= BESIDE * long[to] {
            return None;
        }
        let mut pole = uv;
        let is_low = uv[to] - chart.lo[to] < chart.hi[to] - uv[to];
        pole[to] = if is_low { chart.lo[to] } else { chart.hi[to] };
        bend(face, pole).is_none().then_some(pole)
    })
}

/// The bend at a place where only the parameters fail: come to from inside
/// along three lines, which must agree. The outer `None`: `left` readings are
/// not enough.
fn at_pole(face: &Face, chart: &FaceChart, pole: DVec2, left: &mut usize) -> Option<Option<f64>> {
    *left = left.checked_sub(6 * TOWARDS)?;
    let size = chart.hi - chart.lo;
    let towards = |axis: usize| -> Option<f64> {
        let middle = 0.5 * (chart.lo[axis] + chart.hi[axis]);
        let way = size[axis] * (middle - pole[axis]).signum();
        let mut values = Vec::new();
        for share in [None, Some(0.21), Some(0.67)] {
            let mut from = pole;
            if let Some(s) = share {
                from[1 - axis] = chart.lo[1 - axis] + size[1 - axis] * s;
            }
            values.push(limit(|x| {
                let mut uv = from;
                uv[axis] += way * x;
                bend(face, uv)
            })?);
        }
        let agree = |v: &f64| (v - values[0]).abs() <= ONE * values[0].abs();
        values.iter().all(agree).then_some(values[0])
    };
    Some(towards(1).or_else(|| towards(0)))
}

/// The top of the paraboloid through the values round a place, in steps: a
/// ridge that runs askew to the parameters is not climbed by steps along them.
/// `around` as in [`climb`].
fn top(value: f64, around: &[Option<f64>; 8]) -> Option<DVec2> {
    let mut k = [0.0; 8];
    for (to, from) in k.iter_mut().zip(around) {
        *to = (*from)?;
    }
    let (gu, gv) = (0.5 * (k[0] - k[1]), 0.5 * (k[2] - k[3]));
    let (uu, vv) = (k[0] + k[1] - 2.0 * value, k[2] + k[3] - 2.0 * value);
    let uv = 0.25 * (k[4] + k[5] - k[6] - k[7]);
    let det = uu * vv - uv * uv;
    (uu < 0.0 && det > 0.0)
        .then(|| DVec2::new(uv * gv - vv * gu, uv * gu - uu * gv) / det)
        .filter(|d| d.is_finite())
}

/// Climbs from a place inside the face to the peak beside it. With a pole when
/// it goes on up to a place without a value.
fn climb(
    face: &Face,
    chart: &FaceChart,
    (mut uv, mut value): (DVec2, f64),
    step: DVec2,
    left: &mut usize,
) -> Option<(DVec2, f64, Option<DVec2>)> {
    let (mut share, mut moves) = (0.5, 0);
    let mut blind = None;
    for _ in 0..HALVINGS {
        loop {
            *left = left.checked_sub(9)?;
            blind = None;
            let mut next = None;
            let mut around = [None; 8];
            let ways = [
                (1.0, 0.0),
                (-1.0, 0.0),
                (0.0, 1.0),
                (0.0, -1.0),
                (1.0, 1.0),
                (-1.0, -1.0),
                (1.0, -1.0),
                (-1.0, 1.0),
            ];
            let place = |by: DVec2| (uv + by * step * share).clamp(chart.lo, chart.hi);
            for (seen, (a, b)) in around.iter_mut().zip(ways) {
                let to = place(DVec2::new(a, b));
                *seen = bend(face, to);
                match *seen {
                    None => blind = Some(to),
                    Some(k) => {
                        let above = next.map_or(value, |n: (DVec2, f64)| n.1);
                        if k > above * (1.0 + 1e-15) && chart.inside_uv(to) {
                            next = Some((to, k));
                        }
                    }
                }
            }
            if let Some(by) = top(value, &around) {
                let to = place(by);
                let above = next.map_or(value, |n| n.1);
                if let Some(k) = bend(face, to).filter(|k| *k > above * (1.0 + 1e-15)) {
                    if chart.inside_uv(to) {
                        next = Some((to, k));
                    }
                }
            }
            let Some(next) = next else {
                break;
            };
            (uv, value) = next;
            moves += 1;
            if moves > 400 {
                break;
            }
        }
        share *= 0.5;
    }
    Some((uv, value, blind))
}

/// Pieces an edge is read at.
const ALONG: usize = 32;

fn of_edge(face: &Face, edge: &Edge, found: &mut Found, left: &mut usize) -> Option<()> {
    *left = left.checked_sub((ALONG + 1 + 42) * AT_POINT)?;
    let at = |t: f64| bend(face, face.surface.project(edge.eval(t)));
    let place = |k: usize| edge.t0 + (edge.t1 - edge.t0) * k as f64 / ALONG as f64;
    let read: Vec<Option<f64>> = (0..=ALONG).map(|k| at(place(k))).collect();
    let top = (0..=ALONG).filter_map(|k| read[k].map(|v| (k, v)));
    let Some((k, value)) = top.max_by(|a, b| a.1.total_cmp(&b.1)) else {
        return Some(());
    };
    let beside = [k.saturating_sub(1), (k + 1).min(ALONG)];
    // It rises towards a place without a value: that is no peak.
    if let Some(&b) = beside.iter().find(|&&b| read[b].is_none()) {
        let rises = beside
            .iter()
            .any(|&b| read[b].is_some_and(|v| v < value * (1.0 - 1e-9)));
        if rises {
            *left = left.checked_sub(TOWARDS * AT_POINT)?;
            let (end, way) = (place(b), (place(k) - place(b)) * ALONG as f64);
            match limit(|x| at(end + way * x)) {
                Some(value) => found.take(edge.eval(end), value),
                None => found.goes_on = true,
            }
            return Some(());
        }
    }
    found.take(edge.eval(place(k)), value);
    let [a, b] = beside.map(place);
    let (t, value) = highest(a, b, |t| at(t).unwrap_or(f64::NEG_INFINITY));
    found.take(edge.eval(t), value);
    Some(())
}
