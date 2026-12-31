// SPDX-License-Identifier: AGPL-3.0-or-later
//! How far a curve or surface lies from what it was before its control points
//! were moved, by the nearest point (docs/design/freeform-core.md §12). The
//! distance at equal parameters is only an upper bound: points that slide inside
//! a surface change it and not the shape.

use crate::freeform::Input;
use glam::{DVec2, DVec3};
use kangal_kernel::bspline::{BsplineCurve, BsplineSurface};

/// Places read per knot field, at most, and per direction in all.
const PER_FIELD: usize = 8;
const MOST: usize = 72;

/// How often the best place is looked for again with half the step.
const HALVINGS: usize = 5;

/// What was read, mm.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Moved {
    /// The furthest out (along the old normal; of a curve: the furthest) and
    /// where.
    pub out: (f64, DVec3),
    /// The furthest in, as a positive number.
    pub inward: (f64, DVec3),
    /// The largest move of a point of the net; no place of the shape can have
    /// moved further.
    pub net: f64,
    /// The new surface in triangles with the distance at each corner.
    pub shape: Vec<([DVec3; 3], [f64; 3])>,
}

/// The places to read along a direction with these knots.
fn places(knots: &[f64], [a, b]: [f64; 2]) -> Vec<f64> {
    let mut marks = vec![a];
    for &k in knots {
        if k > marks[marks.len() - 1] && k < b {
            marks.push(k);
        }
    }
    marks.push(b);
    let fields = marks.len() - 1;
    let per = (MOST / fields).clamp(1, PER_FIELD);
    let mut out = vec![a];
    for w in marks.windows(2) {
        out.extend((1..=per).map(|k| w[0] + (w[1] - w[0]) * k as f64 / per as f64));
    }
    out
}

/// Climbs from `best` to where `read` is largest, with steps that halve.
fn climbed(
    mut best: (f64, DVec2),
    mut step: DVec2,
    [lo, hi]: [DVec2; 2],
    read: impl Fn(DVec2) -> f64,
) -> (f64, DVec2) {
    for _ in 0..HALVINGS {
        step *= 0.5;
        let from = best.1;
        for dx in [-1.0, 0.0, 1.0] {
            for dy in [-1.0, 0.0, 1.0] {
                let q = (from + step * DVec2::new(dx, dy)).clamp(lo, hi);
                let v = read(q);
                if v > best.0 {
                    best = (v, q);
                }
            }
        }
    }
    best
}

fn surfaces(old: &BsplineSurface, new: &BsplineSurface) -> Moved {
    let read = |uv: DVec2| {
        let p = new.eval(uv);
        // Points move a little against the surface, so its place is close.
        let foot = old
            .project_from(p, uv, f64::INFINITY)
            .unwrap_or_else(|| old.project(p));
        (p, (p - old.eval(foot)).dot(old.normal(foot)))
    };
    let dom = new.domain();
    let us = places(new.knots(0), dom[0]);
    let vs = places(new.knots(1), dom[1]);
    let m = vs.len();
    let all: Vec<(DVec3, f64)> = (us.iter())
        .flat_map(|&u| vs.iter().map(move |&v| DVec2::new(u, v)))
        .map(read)
        .collect();
    let step = |t: &[f64]| t.windows(2).map(|w| w[1] - w[0]).fold(0.0, f64::max);
    let steps = DVec2::new(step(&us), step(&vs));
    let ends = [
        DVec2::new(dom[0][0], dom[1][0]),
        DVec2::new(dom[0][1], dom[1][1]),
    ];
    let most = |sign: f64| {
        let mut best = (0.0, DVec2::new(us[0], vs[0]));
        for (k, (_, e)) in all.iter().enumerate() {
            if sign * e > best.0 {
                best = (sign * e, DVec2::new(us[k / m], vs[k % m]));
            }
        }
        if best.0 > 0.0 {
            best = climbed(best, steps, ends, |uv| sign * read(uv).1);
        }
        (best.0, new.eval(best.1))
    };
    let mut shape = Vec::with_capacity(2 * all.len());
    for i in 1..us.len() {
        for j in 1..m {
            let c = [
                (i - 1) * m + j - 1,
                i * m + j - 1,
                i * m + j,
                (i - 1) * m + j,
            ];
            for t in [[c[0], c[1], c[2]], [c[0], c[2], c[3]]] {
                shape.push((t.map(|k| all[k].0), t.map(|k| all[k].1)));
            }
        }
    }
    Moved {
        out: most(1.0),
        inward: most(-1.0),
        net: 0.0,
        shape,
    }
}

fn curves(old: &BsplineCurve, new: &BsplineCurve) -> Moved {
    let [a, b] = new.domain();
    let read = |t: f64| new.eval(t).distance(old.closest(new.eval(t)).1);
    let ts = places(new.knots(), [a, b]);
    let mut best = (0.0, DVec2::new(a, 0.0));
    for &t in &ts {
        let e = read(t);
        if e > best.0 {
            best = (e, DVec2::new(t, 0.0));
        }
    }
    let step = ts.windows(2).map(|w| w[1] - w[0]).fold(0.0, f64::max);
    if best.0 > 0.0 {
        let ends = [DVec2::new(a, 0.0), DVec2::new(b, 0.0)];
        best = climbed(best, DVec2::new(step, 0.0), ends, |q| read(q.x));
    }
    Moved {
        out: (best.0, new.eval(best.1.x)),
        ..Moved::default()
    }
}

/// How far `new` lies from `old`; none when one is a curve and the other a
/// surface.
pub fn moved(old: &Input, new: &Input) -> Option<Moved> {
    let mut found = match (old, new) {
        (Input::Curve(a), Input::Curve(b)) => curves(a, b),
        (Input::Surface(a, _), Input::Surface(b, _)) => surfaces(a, b),
        _ => return None,
    };
    let (a, b) = (old.net_lines().0, new.net_lines().0);
    if a.len() == b.len() {
        found.net = a
            .iter()
            .zip(&b)
            .map(|(p, q)| p.distance(*q))
            .fold(0.0, f64::max);
    }
    Some(found)
}
