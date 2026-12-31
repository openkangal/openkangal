// SPDX-License-Identifier: AGPL-3.0-or-later
//! Two states of a sheet over each other (docs/design/hand-over.md, "Two
//! states of a drawing"): by the strokes, not by pixels. What lies on the
//! same line or circle is compared stretch by stretch; texts by their words
//! and place, hatches by their border, free curves by their largest distance.

mod stretch;

use crate::drawing_dim_box::stroke_box;
use glam::DVec2;
use kangal_kernel::draw2d::{Pen, Prim, Sheet, Stroke};
use std::f64::consts::TAU;
use stretch::{less, Track, Tracks};

/// Lengths are the same within this, mm on the paper.
pub const TOLERANCE: f64 = 0.01;
/// Changes that lie as near as this are one row.
pub const NEAR: f64 = 5.0;
/// A chain of at least so many points is a free curve.
const FREE: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fate {
    OnlyOld,
    OnlyNew,
    /// There on both, drawn with another pen or line type.
    Restyled,
    Common,
}

/// A stroke or a part of one, and what became of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub fate: Fate,
    pub stroke: Stroke,
}

/// Changes near each other: how many pieces of each kind, and their box.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub min: DVec2,
    pub max: DVec2,
    pub old: usize,
    pub new: usize,
    pub restyled: usize,
    /// The words that went and that came.
    pub words: [Vec<String>; 2],
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Overlay {
    pub pieces: Vec<Piece>,
    pub places: Vec<Place>,
}

fn same_pen(a: &Pen, b: &Pen) -> bool {
    a.line == b.line && (a.width - b.width).abs() < 1e-6 && a.color == b.color
}

/// The straight and round pieces of a stroke; `None`: it is none of them.
fn tracks(prim: &Prim) -> Option<Vec<Track>> {
    let chain = |points: &[DVec2], closed: bool| -> Vec<Track> {
        let last = points.last().zip(points.first());
        let back = last.filter(|_| closed && points.len() > 2);
        let pairs = points.windows(2).map(|w| (w[0], w[1]));
        let all = pairs.chain(back.map(|(a, b)| (*a, *b)));
        all.filter_map(|(a, b)| Track::line(a, b)).collect()
    };
    match prim {
        Prim::Line { a, b } => Some(Track::line(*a, *b).into_iter().collect()),
        Prim::Circle { center, radius } => Some(vec![Track::arc(*center, *radius, 0.0, TAU)]),
        Prim::Arc {
            center,
            radius,
            start,
            end,
        } => Some(vec![Track::arc(*center, *radius, *start, *end)]),
        Prim::Polyline { points, closed } if points.len() < FREE => Some(chain(points, *closed)),
        _ => None,
    }
}

fn drawn(track: Track, pen: Pen) -> Stroke {
    let prim = match track {
        Track::Line { a, b } => Prim::Line { a, b },
        Track::Arc { c, r, span, .. } if span >= TAU - 1e-9 => Prim::Circle {
            center: c,
            radius: r,
        },
        Track::Arc { c, r, start, span } => Prim::Arc {
            center: c,
            radius: r,
            start,
            end: start + span,
        },
    };
    Stroke { prim, pen }
}

fn to_chain(p: DVec2, chain: &[DVec2]) -> f64 {
    let one = |w: &[DVec2]| {
        let d = w[1] - w[0];
        let t = ((p - w[0]).dot(d) / d.length_squared().max(1e-300)).clamp(0.0, 1.0);
        p.distance(w[0] + d * t)
    };
    chain.windows(2).map(one).fold(f64::INFINITY, f64::min)
}

/// Is every corner of either within `tol` of the other?
fn same_chain(a: &[DVec2], b: &[DVec2], tol: f64) -> bool {
    let within = |a: &[DVec2], b: &[DVec2]| a.iter().all(|p| to_chain(*p, b) <= tol);
    within(a, b) && within(b, a)
}

fn closed_chain(points: &[DVec2]) -> Vec<DVec2> {
    points.iter().chain(points.first()).copied().collect()
}

/// Are two strokes that are no lines and arcs the same, whatever the pen?
fn same_shape(a: &Prim, b: &Prim, tol: f64) -> bool {
    match (a, b) {
        (
            Prim::Text {
                height,
                angle,
                text,
                ..
            },
            Prim::Text {
                height: h,
                angle: g,
                text: words,
                ..
            },
        ) => {
            let place = |p: &Prim| stroke_box(p).map(|(lo, hi)| (lo + hi) / 2.0);
            let near = place(a)
                .zip(place(b))
                .is_none_or(|(p, q)| p.distance(q) <= tol);
            let turn = (angle - g + TAU / 2.0).rem_euclid(TAU) - TAU / 2.0;
            text == words && near && (height - h).abs() <= tol && turn.abs() <= stretch::TURN
        }
        (
            Prim::Polyline { points, closed },
            Prim::Polyline {
                points: other,
                closed: too,
            },
        ) => {
            let chain = |p: &[DVec2], closed: bool| match closed {
                true => closed_chain(p),
                false => p.to_vec(),
            };
            same_chain(&chain(points, *closed), &chain(other, *too), tol)
        }
        (
            Prim::Area { loops, pattern },
            Prim::Area {
                loops: others,
                pattern: other,
            },
        ) => {
            let hatch = match (pattern, other) {
                (None, None) => true,
                (Some(p), Some(q)) => {
                    let turn = (p.0 - q.0).sin().abs();
                    turn <= stretch::TURN && (p.1 - q.1).abs() <= tol
                }
                _ => false,
            };
            // Each border has its like; their order says nothing.
            let has = |l: &Vec<DVec2>, all: &[Vec<DVec2>]| {
                let own = closed_chain(l);
                all.iter().any(|o| same_chain(&own, &closed_chain(o), tol))
            };
            hatch
                && loops.len() == others.len()
                && loops.iter().all(|l| has(l, others))
                && others.iter().all(|l| has(l, loops))
        }
        _ => false,
    }
}

fn boxes_near(a: &Prim, b: &Prim, tol: f64) -> bool {
    match (stroke_box(a), stroke_box(b)) {
        (Some(a), Some(b)) => a.0.distance(b.0) <= 4.0 * tol && a.1.distance(b.1) <= 4.0 * tol,
        _ => false,
    }
}

/// What `own` has that `other` has not, and with `both` the rest too, told
/// as `gone`.
fn one_way(own: &Sheet, other: &Sheet, gone: Fate, both: bool, out: &mut Vec<Piece>) {
    let tol = TOLERANCE;
    let mut known = Tracks::default();
    let mut rest = Vec::new();
    for (k, s) in other.strokes.iter().enumerate() {
        match tracks(&s.prim) {
            Some(all) => all.into_iter().for_each(|t| known.add(t, k)),
            None => rest.push(s),
        }
    }
    let mut add = |fate, stroke| {
        if fate == gone || both {
            out.push(Piece { fate, stroke });
        }
    };
    for s in &own.strokes {
        let Some(all) = tracks(&s.prim) else {
            let like = |o: &&&Stroke| {
                boxes_near(&s.prim, &o.prim, tol) && same_shape(&s.prim, &o.prim, tol)
            };
            let found: Vec<&&Stroke> = rest.iter().filter(like).collect();
            let fate = match found.iter().any(|o| same_pen(&s.pen, &o.pen)) {
                true => Fate::Common,
                false if found.is_empty() => gone,
                false => Fate::Restyled,
            };
            add(fate, s.clone());
            continue;
        };
        for track in all {
            let (whole, least) = ([track.whole()], track.least(tol));
            let (mut any, mut alike) = (Vec::new(), Vec::new());
            for (o, k) in known.near(&track) {
                let spans = track.covered_by(&o, tol);
                if same_pen(&s.pen, &other.strokes[k].pen) {
                    alike.extend(spans.iter().copied());
                }
                any.extend(spans);
            }
            let away = less(&whole, &any, least);
            let not_alike = less(&whole, &alike, least);
            let restyled = less(&not_alike, &away, least);
            let common = less(&whole, &not_alike, least);
            for (fate, spans) in [
                (gone, away),
                (Fate::Restyled, restyled),
                (Fate::Common, common),
            ] {
                for span in spans {
                    add(fate, drawn(track.piece(span), s.pen));
                }
            }
        }
    }
}

/// `old` and `new` over each other. What both have is told once, as the new
/// one draws it.
pub fn overlay(old: &Sheet, new: &Sheet) -> Overlay {
    let mut pieces = Vec::new();
    one_way(new, old, Fate::OnlyNew, true, &mut pieces);
    one_way(old, new, Fate::OnlyOld, false, &mut pieces);
    let places = places(&pieces);
    Overlay { pieces, places }
}

fn root(of: &mut [usize], mut k: usize) -> usize {
    while of[k] != k {
        of[k] = of[of[k]];
        k = of[k];
    }
    k
}

/// The changes, those within [`NEAR`] of each other together, from the top
/// of the sheet down.
fn places(pieces: &[Piece]) -> Vec<Place> {
    let changed = pieces.iter().filter(|p| p.fate != Fate::Common);
    let mut all: Vec<(DVec2, DVec2, &Piece)> = changed
        .filter_map(|p| stroke_box(&p.stroke.prim).map(|(lo, hi)| (lo, hi, p)))
        .collect();
    all.sort_by(|a, b| a.0.x.total_cmp(&b.0.x));
    let mut of: Vec<usize> = (0..all.len()).collect();
    let mut open: Vec<usize> = Vec::new();
    for k in 0..all.len() {
        let (lo, hi, _) = all[k];
        open.retain(|&j| all[j].1.x + NEAR >= lo.x);
        for &j in &open {
            if all[j].0.y <= hi.y + NEAR && lo.y <= all[j].1.y + NEAR {
                let (a, b) = (root(&mut of, j), root(&mut of, k));
                of[a] = b;
            }
        }
        open.push(k);
    }
    let mut out: Vec<(usize, Place)> = Vec::new();
    for (k, (lo, hi, piece)) in all.iter().enumerate() {
        let r = root(&mut of, k);
        let at = out.iter().position(|(id, _)| *id == r);
        let at = at.unwrap_or_else(|| {
            let fresh = Place {
                min: *lo,
                max: *hi,
                old: 0,
                new: 0,
                restyled: 0,
                words: Default::default(),
            };
            out.push((r, fresh));
            out.len() - 1
        });
        let place = &mut out[at].1;
        place.min = place.min.min(*lo);
        place.max = place.max.max(*hi);
        let words = match piece.fate {
            Fate::OnlyOld => {
                place.old += 1;
                0
            }
            Fate::OnlyNew => {
                place.new += 1;
                1
            }
            _ => {
                place.restyled += 1;
                continue;
            }
        };
        if let Prim::Text { text, .. } = &piece.stroke.prim {
            place.words[words].push(text.clone());
        }
    }
    out.sort_by(|a, b| b.1.max.y.total_cmp(&a.1.max.y));
    out.into_iter().map(|(_, p)| p).collect()
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
