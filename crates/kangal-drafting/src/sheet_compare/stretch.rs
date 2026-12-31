// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a stroke lies on and which stretch of it is drawn: a line drawn in
//! two pieces, or backwards, lies where the whole one does.

use glam::DVec2;
use std::collections::HashMap;
use std::f64::consts::{PI, TAU};

/// Two directions are the same within this, radians.
pub const TURN: f64 = 1e-4;

/// Parts of a stroke, by its own parameter.
pub type Spans = Vec<(f64, f64)>;

/// `from` without `cut`; what is left shorter than `least` is rounding.
pub fn less(from: &[(f64, f64)], cut: &[(f64, f64)], least: f64) -> Spans {
    let mut left: Spans = from.to_vec();
    for (lo, hi) in cut {
        let mut next = Vec::with_capacity(left.len() + 1);
        for (a, b) in left {
            if *hi <= a || *lo >= b {
                next.push((a, b));
                continue;
            }
            if *lo > a {
                next.push((a, *lo));
            }
            if *hi < b {
                next.push((*hi, b));
            }
        }
        left = next;
    }
    left.retain(|(a, b)| b - a > least);
    left
}

/// A straight piece, or one of a circle, counter-clockwise.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Track {
    Line {
        a: DVec2,
        b: DVec2,
    },
    Arc {
        c: DVec2,
        r: f64,
        start: f64,
        span: f64,
    },
}

impl Track {
    /// `None`: a point.
    pub fn line(a: DVec2, b: DVec2) -> Option<Track> {
        (a.distance(b) > 1e-9).then_some(Track::Line { a, b })
    }

    pub fn arc(c: DVec2, r: f64, start: f64, end: f64) -> Track {
        let span = (end - start).rem_euclid(TAU);
        // From an angle back to itself is the whole circle.
        let span = if span < 1e-12 { TAU } else { span };
        Track::Arc { c, r, start, span }
    }

    /// The parameter runs over the length in mm, or over the angle.
    pub fn whole(&self) -> (f64, f64) {
        match self {
            Track::Line { a, b } => (0.0, a.distance(*b)),
            Track::Arc { span, .. } => (0.0, *span),
        }
    }

    /// `tol` mm as a difference of the parameter.
    pub fn least(&self, tol: f64) -> f64 {
        match self {
            Track::Line { .. } => tol,
            Track::Arc { r, .. } => tol / r.max(1e-9),
        }
    }

    /// The part between two parameters.
    pub fn piece(&self, (s, t): (f64, f64)) -> Track {
        match *self {
            Track::Line { a, b } => {
                let d = (b - a).normalize_or_zero();
                Track::Line {
                    a: a + d * s,
                    b: a + d * t,
                }
            }
            Track::Arc { c, r, start, .. } => Track::Arc {
                c,
                r,
                start: start + s,
                span: t - s,
            },
        }
    }

    /// Which stretches of this one `other` covers when both lie on the same
    /// line or circle within `tol`; empty otherwise.
    pub fn covered_by(&self, other: &Track, tol: f64) -> Spans {
        match (*self, *other) {
            (Track::Line { a, b }, Track::Line { a: p, b: q }) => {
                let d = (b - a).normalize_or_zero();
                let e = (q - p).normalize_or_zero();
                // The ends of the shorter one lie on the longer one.
                let near = match a.distance(b) <= p.distance(q) {
                    true => [a, b].iter().all(|x| (x - p).perp_dot(e).abs() <= tol),
                    false => [p, q].iter().all(|x| (x - a).perp_dot(d).abs() <= tol),
                };
                if d.perp_dot(e).abs() > TURN || !near {
                    return Spans::new();
                }
                let (s, t) = ((p - a).dot(d), (q - a).dot(d));
                vec![(s.min(t) - tol, s.max(t) + tol)]
            }
            (
                Track::Arc { c, r, start, .. },
                Track::Arc {
                    c: k,
                    r: q,
                    start: from,
                    span,
                },
            ) => {
                if c.distance(k) > tol || (r - q).abs() > tol {
                    return Spans::new();
                }
                let (off, more) = ((from - start).rem_euclid(TAU), self.least(tol));
                let one = |lo: f64| (lo - more, lo + span + more);
                vec![one(off - TAU), one(off)]
            }
            _ => Spans::new(),
        }
    }
}

/// Tracks to be found by where they lie: raster cells and their neighbours,
/// so that a value on the border of a cell is not missed.
#[derive(Default)]
pub struct Tracks {
    all: Vec<(Track, usize)>,
    cells: HashMap<(bool, i64, i64), Vec<usize>>,
}

/// The widths of a cell: 1 mm, and an angle.
const WIDE: f64 = 1.0;
const TURNED: f64 = 1e-3;

/// The cell of a track; a line whose direction is near the seam at 180
/// degrees is in a second one too.
fn cells_of(t: &Track) -> Vec<(bool, i64, i64)> {
    let cell = |v: f64, wide: f64| (v / wide).round() as i64;
    match t {
        Track::Arc { c, .. } => vec![(false, cell(c.x, WIDE), cell(c.y, WIDE))],
        Track::Line { a, b } => {
            let w = (b - a).to_angle().rem_euclid(PI);
            let h = DVec2::from_angle(w).perp_dot((a + b) / 2.0);
            let mut out = vec![(true, cell(w, TURNED), cell(h, WIDE))];
            for (w, h) in [(w - PI, -h), (w + PI, -h)] {
                if (-2.0 * TURNED..PI + 2.0 * TURNED).contains(&w) {
                    out.push((true, cell(w, TURNED), cell(h, WIDE)));
                }
            }
            out
        }
    }
}

impl Tracks {
    /// `id` is given back by [`Self::near`].
    pub fn add(&mut self, track: Track, id: usize) {
        for cell in cells_of(&track) {
            self.cells.entry(cell).or_default().push(self.all.len());
        }
        self.all.push((track, id));
    }

    /// Those that may lie on the same line or circle as `track`.
    pub fn near(&self, track: &Track) -> Vec<(Track, usize)> {
        let mut found = Vec::new();
        for (line, i, j) in cells_of(track) {
            for di in -1..=1 {
                for dj in -1..=1 {
                    let here = self.cells.get(&(line, i + di, j + dj));
                    found.extend(here.into_iter().flatten().copied());
                }
            }
        }
        found.sort_unstable();
        found.dedup();
        found.into_iter().map(|k| self.all[k]).collect()
    }
}
