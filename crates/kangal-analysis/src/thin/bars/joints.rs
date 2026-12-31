// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where bonded bars are joined, and the points that move as one through that.
//!
//! The end of a bar is joined to the place of the other's line across from it. Bars
//! that lie along each other are joined all along: two strips of different materials
//! then bend as one. Others are joined where their lines come nearest.

use super::shape::Foot;
use super::{BarPart, BarShape};
use crate::thin::several::Weld;
use crate::AnalysisError;
use glam::DVec3;
use kangal_shell::{Link, Place};

/// Places on each of two bars looked at for whether they lie along each other.
const LOOKED: usize = 16;
/// The cosine up to which they do: about 1 degree.
const BESIDE: f64 = 0.9998;

/// Two bars and the places on them that are joined.
pub(super) struct Joint<'a> {
    pub bars: [usize; 2],
    /// 0 to 1.
    pub at: [f64; 2],
    /// The end whose face is joined.
    pub ends: [Option<usize>; 2],
    pub name: &'a str,
}

/// Where the lines `a + s u` and `b + t v`, `s` and `t` from 0 to 1, come nearest.
fn nearest_of([a, u]: [DVec3; 2], [b, v]: [DVec3; 2]) -> [f64; 2] {
    let on = |x: DVec3, from: DVec3, way: DVec3| {
        ((x - from).dot(way) / way.length_squared()).clamp(0.0, 1.0)
    };
    // Back and forth between both: every step comes nearer.
    let between = |s: f64| on(a + u * s, b, v);
    let mut s = 0.5;
    let square = u.length_squared() * v.length_squared() - u.dot(v).powi(2);
    if square > 1e-9 * u.length_squared() * v.length_squared() {
        let w = b - a;
        s = (w.dot(u) * v.length_squared() - w.dot(v) * u.dot(v)) / square;
        s = s.clamp(0.0, 1.0);
    }
    for _ in 0..8 {
        s = on(b + v * between(s), a, u);
    }
    [s, between(s)]
}

/// The same for two bars, 0 to 1 on each.
fn passing(one: &BarShape, two: &BarShape) -> [f64; 2] {
    let lines = |s: &BarShape| -> Vec<([DVec3; 2], [f64; 2])> {
        let parts = s.parts();
        let both = s.way.points.windows(2).zip(parts.windows(2));
        both.map(|(w, p)| ([w[0], w[1] - w[0]], [p[0], p[1]]))
            .collect()
    };
    let (ours, theirs) = (lines(one), lines(two));
    let mut best = (f64::INFINITY, [0.0; 2]);
    for (a, p) in &ours {
        for (b, q) in &theirs {
            let [s, t] = nearest_of(*a, *b);
            let far = (a[0] + a[1] * s).distance(b[0] + b[1] * t);
            if far < best.0 {
                best = (far, [p[0] + s * (p[1] - p[0]), q[0] + t * (q[1] - q[0])]);
            }
        }
    }
    best.1
}

/// The places at which two bars that lie along each other are joined; none when they
/// do not.
fn beside(one: &BarShape, two: &BarShape, gap: f64) -> Vec<[f64; 2]> {
    let far = 0.51 * (one.width() + two.width()) + gap;
    // The places on `b` across from even ones on `a`.
    let across = |a: &BarShape, b: &BarShape| -> Vec<[f64; 2]> {
        let one = |k: usize| {
            let t = k as f64 / LOOKED as f64;
            let x = a.at(t);
            let Foot { at, along, t: on } = b.foot(x);
            let way = x - at;
            let own = a.foot(x).along;
            let is_beside = own.dot(along).abs() > BESIDE
                && way.length() < far
                && way.dot(along).abs() < 1e-3 * b.length();
            is_beside.then_some([t, on])
        };
        (0..=LOOKED).filter_map(one).collect()
    };
    let mut out = across(one, two);
    out.extend(across(two, one).into_iter().map(|[t, s]| [s, t]));
    out.sort_by(|a, b| a[0].total_cmp(&b[0]));
    out.dedup_by(|a, b| (a[0] - b[0]).abs() < 1e-5);
    let stretch = match (out.first(), out.last()) {
        (Some(a), Some(b)) => (b[0] - a[0]) * one.length(),
        _ => 0.0,
    };
    if stretch <= one.width().max(two.width()) {
        out.clear();
    }
    out
}

pub(super) fn joints<'a>(
    parts: &[BarPart],
    welds: &'a [Weld],
) -> Result<Vec<Joint<'a>>, AnalysisError> {
    let mut out = Vec::new();
    for weld in welds {
        let [one, two] = weld.bodies;
        if one == two || one.max(two) >= parts.len() {
            return Err(AnalysisError::BadInput("the bodies of a weld"));
        }
        let shape = |k: usize| parts[weld.bodies[k]].shape;
        let ends = |k: usize| -> Vec<usize> {
            let is_on = |end: &usize| {
                let own = &shape(k).end_faces[*end];
                weld.faces[k].iter().any(|f| own.contains(f))
            };
            (0..2).filter(is_on).collect()
        };
        let mut add = |at: [f64; 2], ends: [Option<usize>; 2]| {
            out.push(Joint {
                bars: weld.bodies,
                at,
                ends,
                name: &weld.name,
            });
        };
        let (own, other) = (ends(0), ends(1));
        // From an end of bar `k` to the other one: its end that is joined too, or
        // the place beside.
        let across = |k: usize, end: usize| {
            let x = shape(k).ends[end];
            let to = 1 - k;
            let near = ends(to).into_iter().min_by(|a, b| {
                let far = |e: &usize| shape(to).ends[*e].distance(x);
                far(a).total_cmp(&far(b))
            });
            match near {
                Some(end) => (end as f64, Some(end)),
                None => (shape(to).foot(x).t, None),
            }
        };
        if !own.is_empty() {
            for end in own {
                let (at, to) = across(0, end);
                add([end as f64, at], [Some(end), to]);
            }
        } else if !other.is_empty() {
            for end in other {
                let (at, to) = across(1, end);
                add([at, end as f64], [to, Some(end)]);
            }
        } else {
            let along = beside(shape(0), shape(1), weld.gap);
            match along.is_empty() {
                true => add(passing(shape(0), shape(1)), [None; 2]),
                false => along.into_iter().for_each(|at| add(at, [None; 2])),
            }
        }
    }
    Ok(out)
}

/// Points that move as one; the first of each group is free or held, the others
/// follow.
pub(super) struct Groups {
    /// What each point follows, itself for the first of a group.
    over: Vec<u32>,
    pub held: Vec<bool>,
    /// Held in every way.
    pub clamped: Vec<bool>,
}

impl Groups {
    pub fn new(points: usize) -> Groups {
        Groups {
            over: (0..points as u32).collect(),
            held: vec![false; points],
            clamped: vec![false; points],
        }
    }

    pub fn first(&self, mut p: u32) -> u32 {
        while self.over[p as usize] != p {
            p = self.over[p as usize];
        }
        p
    }

    /// The link that joins `p` and `q`; none when they are joined already, or both do
    /// not move at all.
    pub fn join(&mut self, p: u32, q: u32, name: &str) -> Result<Option<Link>, AnalysisError> {
        let (a, b) = (self.first(p), self.first(q));
        if a == b || self.clamped[a as usize] && self.clamped[b as usize] {
            return Ok(None);
        }
        let (goes, to) =
            match (self.held[a as usize], self.held[b as usize]) {
                (true, true) => return Err(super::build::named(
                    name,
                    "the ends of both bars are held where they are joined: hold only one of them",
                )),
                (true, false) => (b, p),
                _ => (a, q),
            };
        self.over[goes as usize] = to;
        Ok(Some(Link::Follow {
            place: Place::Point(goes),
            of: vec![(to, 1.0)],
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_come_nearest() {
        // Across each other, and beside each other.
        let a = [DVec3::ZERO, DVec3::X * 100.0];
        let b = [DVec3::new(30.0, -20.0, 5.0), DVec3::Y * 80.0];
        let [s, t] = nearest_of(a, b);
        assert!((s - 0.3).abs() < 1e-9 && (t - 0.25).abs() < 1e-9);
        let beside = [DVec3::new(80.0, 0.0, 5.0), DVec3::X * 100.0];
        let [s, t] = nearest_of(a, beside);
        let gap = (a[0] + a[1] * s) - (beside[0] + beside[1] * t);
        assert!((gap.length() - 5.0).abs() < 1e-9, "{s} {t}");
    }

    /// Three bars in a ring: the third joint is there already.
    #[test]
    fn a_ring_of_joints_does_not_run_in_a_circle() {
        let mut g = Groups::new(3);
        g.held[0] = true;
        assert!(g.join(0, 1, "a").unwrap().is_some());
        assert!(g.join(1, 2, "b").unwrap().is_some());
        assert!(g.join(2, 0, "c").unwrap().is_none());
        assert!((0..3).all(|p| g.first(p) == 0));
        let mut both = Groups::new(2);
        both.held.fill(true);
        assert!(both.join(0, 1, "a").is_err());
        both.clamped.fill(true);
        assert!(both.join(0, 1, "a").unwrap().is_none());
    }
}
