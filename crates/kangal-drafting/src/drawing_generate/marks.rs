// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is drawn round a view, as lines and texts on the sheet, and whether
//! a dimension more would run into it.

use crate::drawing::View;
use crate::drawing_dim::{dimension_strokes, Dimension};
use crate::drawing_dim_box::strokes_box;
use crate::drawing_view_room::{meets, Rect};
use glam::DVec2;
use kangal_exchange::export::sheet2d::text_box;
use kangal_kernel::draw2d::{Prim, Stroke};

type Line = (DVec2, DVec2);
type Quad = [DVec2; 4];

/// The room kept round a text, paper mm.
const AIR: f64 = 0.5;

/// What one dimension draws.
#[derive(Clone, Debug, Default)]
pub(super) struct Seen {
    pub rect: Option<Rect>,
    lines: Vec<Line>,
    texts: Vec<Quad>,
    /// The dimension line of a length, from end to end.
    along: Option<Line>,
}

impl Seen {
    pub fn of(v: &View, d: &Dimension) -> Seen {
        let mut out = Seen::strokes(&dimension_strokes(v, d));
        out.along = d.linear_frame().and_then(|(p, q, dir)| {
            let on = |p: DVec2| v.to_sheet(d.at() + dir * (p - d.at()).dot(dir));
            let (a, b) = (on(p), on(q));
            let u = (b - a).try_normalize()?;
            // Its whole line: a small one runs on past its arrows and under
            // its text.
            let own = |l: &&Line| [l.0, l.1].iter().all(|p| (*p - a).perp_dot(u).abs() < 1e-6);
            let ends = out.lines.iter().filter(own).flat_map(|l| [l.0, l.1]);
            let far = ends.map(|p| (p - a).dot(u));
            let (lo, hi) = far.fold((0.0, a.distance(b)), |(lo, hi): (f64, f64), t| {
                (lo.min(t), hi.max(t))
            });
            Some((a + u * lo, a + u * hi))
        });
        out
    }

    /// How far along `dir` its text stands from `middle`; 0 without one.
    pub fn text_along(&self, middle: DVec2, dir: DVec2) -> f64 {
        let first = self.texts.first();
        first.map_or(0.0, |t| ((t[0] + t[2]) / 2.0 - middle).dot(dir))
    }

    pub fn strokes(strokes: &[Stroke]) -> Seen {
        let mut out = Seen {
            rect: strokes_box(strokes),
            ..Seen::default()
        };
        for s in strokes {
            match &s.prim {
                Prim::Text {
                    at,
                    height,
                    angle,
                    anchor,
                    text,
                } => out
                    .texts
                    .push(wider(text_box(*at, *height, *angle, *anchor, text))),
                other => out.lines.extend(lines_of(other)),
            }
        }
        out
    }
}

/// The straight pieces of a primitive.
fn lines_of(p: &Prim) -> Vec<Line> {
    let joined =
        |points: &[DVec2]| -> Vec<Line> { points.windows(2).map(|w| (w[0], w[1])).collect() };
    let round = |center: DVec2, radius: f64, start: f64, span: f64| {
        let on = |k: i32| center + DVec2::from_angle(start + span * f64::from(k) / 24.0) * radius;
        joined(&(0..=24).map(on).collect::<Vec<_>>())
    };
    match p {
        Prim::Line { a, b } => vec![(*a, *b)],
        Prim::Polyline { points, closed } => {
            let mut out: Vec<Line> = joined(points);
            if let (true, [first, .., last]) = (*closed, points.as_slice()) {
                out.push((*last, *first));
            }
            out
        }
        Prim::Arc {
            center,
            radius,
            start,
            end,
        } => {
            let span = (end - start).rem_euclid(std::f64::consts::TAU);
            round(*center, *radius, *start, span)
        }
        Prim::Circle { center, radius } => round(*center, *radius, 0.0, std::f64::consts::TAU),
        _ => Vec::new(),
    }
}

/// `q` with a little air on every side.
fn wider(q: Quad) -> Quad {
    let x = (q[1] - q[0]).normalize_or_zero() * AIR;
    let y = (q[3] - q[0]).normalize_or_zero() * AIR;
    [q[0] - x - y, q[1] + x - y, q[2] + x + y, q[3] - x + y]
}

fn rect_of(points: &[DVec2]) -> Rect {
    points.iter().fold(
        (DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY)),
        |(lo, hi), p| (lo.min(*p), hi.max(*p)),
    )
}

/// Do two convex shapes share more than their border? They are apart when a
/// side of one divides them.
fn overlap(a: &[DVec2], b: &[DVec2]) -> bool {
    let divided = |a: &[DVec2], b: &[DVec2]| {
        (0..a.len()).any(|k| {
            let n = (a[(k + 1) % a.len()] - a[k]).perp();
            let along = |c: &[DVec2]| {
                c.iter()
                    .map(|p| p.dot(n))
                    .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), t| {
                        (lo.min(t), hi.max(t))
                    })
            };
            let ((lo, hi), (from, to)) = (along(a), along(b));
            hi <= from || to <= lo
        })
    };
    let boxes = (rect_of(a), rect_of(b));
    // A line has no width: its box may be flat.
    meets(boxes.0, boxes.1, 1e-9) && !divided(a, b) && !divided(b, a)
}

fn crosses(q: &Quad, l: &Line) -> bool {
    overlap(q, &[l.0, l.1])
}

/// Do two lines cross, each inside the other?
fn cut(a: &Line, b: &Line) -> bool {
    let (d, e) = (a.1 - a.0, b.1 - b.0);
    let den = d.perp_dot(e);
    if den.abs() <= 1e-9 * d.length() * e.length() {
        return false;
    }
    let (s, t) = ((b.0 - a.0).perp_dot(e) / den, (b.0 - a.0).perp_dot(d) / den);
    // Lines that end on each other do not cross.
    let inside = |t: f64, long: f64| t * long > 1e-3 && (1.0 - t) * long > 1e-3;
    inside(s, d.length()) && inside(t, e.length())
}

/// Do two lengths lie on one line, or nearer than `apart` beside each other?
fn doubled(a: &Line, b: &Line, apart: f64) -> bool {
    let Some(d) = (a.1 - a.0).try_normalize() else {
        return false;
    };
    let aside = |p: DVec2| (p - a.0).perp_dot(d);
    if aside(b.0).abs() >= apart || (aside(b.0) - aside(b.1)).abs() > 1e-6 {
        return false;
    }
    let far = (a.1 - a.0).length();
    let (s, t) = ((b.0 - a.0).dot(d), (b.1 - a.0).dot(d));
    s.min(t) < far - 1e-3 && s.max(t) > 1e-3
}

/// Everything drawn so far.
#[derive(Clone, Debug, Default)]
pub(super) struct Marks {
    /// The edges of the view, which only texts keep clear of.
    edges: Vec<(Rect, Line)>,
    seen: Vec<Seen>,
}

impl Marks {
    /// The visible edges of `v`.
    pub fn of_edges(v: &View) -> Marks {
        let mut edges = Vec::new();
        for e in v.cache.edges.iter().filter(|e| e.visible) {
            for (a, b) in lines_of(&e.prim.prim()) {
                let line = (v.to_sheet(a), v.to_sheet(b));
                edges.push((rect_of(&[line.0, line.1]), line));
            }
        }
        Marks {
            edges,
            seen: Vec::new(),
        }
    }

    pub fn add(&mut self, seen: Seen) {
        self.seen.push(seen);
    }

    /// How many lines of the others `new` crosses; `None` when it does not
    /// go there: a text on a text, on a line or on an edge, or its line on
    /// that of another length or nearer than `apart` to it.
    pub fn crossed(&self, new: &Seen, apart: f64) -> Option<usize> {
        for t in &new.texts {
            let around = rect_of(t);
            let near = |r: &Rect| meets(*r, around, 1e-9);
            if (self.edges.iter()).any(|(r, l)| near(r) && crosses(t, l)) {
                return None;
            }
        }
        let mut count = 0;
        for o in &self.seen {
            let (Some(a), Some(b)) = (new.rect, o.rect) else {
                continue;
            };
            if !meets(a, b, apart) {
                continue;
            }
            let texts = new.texts.iter().any(|t| {
                o.texts.iter().any(|u| overlap(t, u)) || o.lines.iter().any(|l| crosses(t, l))
            });
            let lines = || (o.texts.iter()).any(|t| new.lines.iter().any(|l| crosses(t, l)));
            let double = || {
                let both = new.along.as_ref().zip(o.along.as_ref());
                both.is_some_and(|(a, b)| doubled(a, b, apart))
            };
            if texts || lines() || double() {
                return None;
            }
            count += (new.lines.iter())
                .map(|l| o.lines.iter().filter(|m| cut(l, m)).count())
                .sum::<usize>();
        }
        Some(count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(x: f64, y: f64) -> DVec2 {
        DVec2::new(x, y)
    }

    #[test]
    fn lines_meet_texts_and_lie_beside_each_other() {
        let text: Quad = [v(0.0, 0.0), v(10.0, 0.0), v(10.0, 3.5), v(0.0, 3.5)];
        assert!(crosses(&text, &(v(5.0, -5.0), v(5.0, 5.0))));
        assert!(crosses(&text, &(v(-5.0, 2.0), v(5.0, 2.0))));
        assert!(!crosses(&text, &(v(-5.0, 4.0), v(15.0, 4.0))));
        assert!(!crosses(&text, &(v(12.0, -5.0), v(12.0, 5.0))));
        let a = (v(0.0, 0.0), v(20.0, 0.0));
        assert!(doubled(&a, &(v(10.0, 3.0), v(30.0, 3.0)), 6.3));
        assert!(!doubled(&a, &(v(10.0, 7.0), v(30.0, 7.0)), 6.3));
        // End to end in one row.
        assert!(!doubled(&a, &(v(20.0, 0.0), v(30.0, 0.0)), 6.3));
        assert!(cut(&a, &(v(5.0, -1.0), v(5.0, 1.0))));
        assert!(!cut(&a, &(v(5.0, 0.0), v(5.0, 1.0))));
    }
}
