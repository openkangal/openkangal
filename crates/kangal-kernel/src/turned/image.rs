// SPDX-License-Identifier: AGPL-3.0-or-later
//! The faces of a body that are not turned about the axis, as areas in the
//! plane of radius and height: whether they stay away from another body. Told
//! by their triangles, less how far the faces may lie off these, and by finer
//! ones only for the faces where that is too much.

use super::outline::Round;
use super::Profile;
use crate::brep::Solid;
use crate::geom::Frame;
use crate::interrupt;
use crate::measure::triangle_sags;
use crate::tess::tessellate_with;
use crate::CIRCLE_SEGMENTS;
use glam::{DVec2, DVec3};
use std::borrow::Cow;

/// The segments per full turn the faces are looked at with, one after the
/// other.
pub(super) const FINENESS: [usize; 4] = [
    CIRCLE_SEGMENTS,
    2 * CIRCLE_SEGMENTS,
    4 * CIRCLE_SEGMENTS,
    8 * CIRCLE_SEGMENTS,
];
/// A triangle is cut in two at most this often in a row: the box of its radii
/// and heights then lies close around it.
const CUTS: usize = 14;

/// A triangle in the frame of the axis, its least and most radius and height,
/// and how far its face may lie off it.
#[derive(Clone)]
pub(super) struct Piece {
    pub l: [DVec3; 3],
    pub lo: DVec2,
    pub hi: DVec2,
    pub sag: f64,
}

/// A face by its triangles, and the box it stays in.
#[derive(Clone)]
pub(super) struct Area {
    pub pieces: Vec<Piece>,
    pub lo: DVec2,
    pub hi: DVec2,
}

#[derive(Clone)]
pub(super) struct Image {
    pub areas: Vec<Area>,
}

pub(super) fn flat(l: DVec3) -> DVec2 {
    DVec2::new(l.x.hypot(l.y), l.z)
}

impl Image {
    /// Of the faces `faces` of `solid`, in their order.
    pub fn of(solid: &Solid, faces: &[usize], axis: &Frame, segments: usize) -> Image {
        // Nothing is known of a face without triangles: it may be anywhere.
        let empty = Area {
            pieces: Vec::new(),
            lo: DVec2::INFINITY,
            hi: DVec2::NEG_INFINITY,
        };
        let mut areas = vec![empty; faces.len()];
        if faces.is_empty() {
            return Image { areas };
        }
        let part = super::like::part(solid, faces);
        let mesh = tessellate_with(&part, segments);
        let sags = triangle_sags(&part, &mesh, segments);
        for (t, sag) in mesh.tris.iter().zip(sags) {
            let Some(area) = areas.get_mut(t.face as usize) else {
                continue;
            };
            let l = t.p.map(|p| axis.to_local(p));
            let (lo, hi) = seen(&l);
            area.lo = area.lo.min(lo - sag);
            area.hi = area.hi.max(hi + sag);
            area.pieces.push(Piece { l, lo, hi, sag });
        }
        for a in areas.iter_mut().filter(|a| a.pieces.is_empty()) {
            (a.lo, a.hi) = (DVec2::NEG_INFINITY, DVec2::INFINITY);
        }
        Image { areas }
    }
}

/// The faces of a body that are not turned, as they are looked at.
pub(super) struct Areas<'a> {
    solid: &'a Solid,
    profile: &'a Profile,
    image: Cow<'a, Image>,
}

impl<'a> Areas<'a> {
    pub fn new(solid: &'a Solid, profile: &'a Profile) -> Areas<'a> {
        Areas {
            solid,
            profile,
            image: Cow::Borrowed(&profile.drawn),
        }
    }

    /// The faces `some` with `segments` per full turn; of the others nothing.
    fn finer(&mut self, some: &[usize], segments: usize) {
        let p = self.profile;
        let faces: Vec<usize> = some.iter().map(|&k| p.others[k]).collect();
        let made = Image::of(self.solid, &faces, &p.axis, segments);
        let image = self.image.to_mut();
        for (&k, area) in some.iter().zip(made.areas) {
            image.areas[k] = area;
        }
    }
}

/// What two areas, or an area and a line, are to each other.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Told {
    Away,
    /// Nearer than they should be.
    Near,
    /// Finer triangles may tell.
    Doubt,
}

/// The areas of the two, as finely as they had to be looked at, when none is
/// nearer to a line or an area of the other than `away`; `None` too when that
/// cannot be told.
pub(super) fn stay_away<'a>(
    mut a: Areas<'a>,
    mut b: Areas<'a>,
    away: f64,
) -> Option<[Cow<'a, Image>; 2]> {
    let all = |x: &Areas| (0..x.image.areas.len()).collect::<Vec<_>>();
    // The areas in doubt beside the lines of the other, and the pairs of areas
    // in doubt.
    let (mut of_a, mut of_b) = (all(&a), all(&b));
    let mut pairs: Vec<(usize, usize)> = of_a
        .iter()
        .flat_map(|&i| of_b.iter().map(move |&j| (i, j)))
        .collect();
    for (step, segments) in FINENESS.into_iter().enumerate() {
        if step > 0 {
            let with = |own: &[usize], more: Vec<usize>| {
                let mut all = [own, more.as_slice()].concat();
                all.sort_unstable();
                all.dedup();
                all
            };
            a.finer(&with(&of_a, pairs.iter().map(|p| p.0).collect()), segments);
            b.finer(&with(&of_b, pairs.iter().map(|p| p.1).collect()), segments);
        }
        let beside_a = doubtful(&of_a, |&i| {
            from_rounds(&a.image.areas[i], &b.profile.rounds, away)
        });
        let beside_b = doubtful(&of_b, |&j| {
            from_rounds(&b.image.areas[j], &a.profile.rounds, away)
        });
        let between = doubtful(&pairs, |&(i, j)| {
            apart(&a.image.areas[i], &b.image.areas[j], away)
        });
        let (Some(x), Some(y), Some(z)) = (beside_a, beside_b, between) else {
            return None;
        };
        (of_a, of_b, pairs) = (x, y, z);
        if of_a.is_empty() && of_b.is_empty() && pairs.is_empty() {
            return Some([a.image, b.image]);
        }
    }
    None
}

/// Those of `some` that are in doubt; `None`: one is too near, or the operation
/// was stopped.
fn doubtful<T: Copy>(some: &[T], told: impl Fn(&T) -> Told) -> Option<Vec<T>> {
    let mut out = Vec::new();
    for (k, x) in some.iter().enumerate() {
        if k % 16 == 0 && interrupt::stopped() {
            return None;
        }
        match told(x) {
            Told::Away => {}
            Told::Near => return None,
            Told::Doubt => out.push(*x),
        }
    }
    Some(out)
}

/// The length of the gap between two boxes; 0 where they meet.
fn gap(a: (DVec2, DVec2), b: (DVec2, DVec2)) -> f64 {
    (a.0 - b.1).max(b.0 - a.1).max(DVec2::ZERO).length()
}

fn from_rounds(area: &Area, rounds: &[Round], away: f64) -> Told {
    let mut told = Told::Away;
    for r in rounds {
        if r.line.from_box(area.lo, area.hi) >= away {
            continue;
        }
        if area.pieces.is_empty() {
            return Told::Doubt;
        }
        for p in &area.pieces {
            match from_line(p, r, away) {
                Told::Away => {}
                // Finer triangles of a face begin with this one.
                Told::Doubt => {
                    told = Told::Doubt;
                    break;
                }
                Told::Near => return Told::Near,
            }
        }
    }
    told
}

fn from_line(p: &Piece, r: &Round, away: f64) -> Told {
    let need = away + p.sag;
    let mut open = vec![(p.l, p.lo, p.hi, 0)];
    while let Some((l, lo, hi, cuts)) = open.pop() {
        if r.line.from_box(lo, hi) >= need {
            continue;
        }
        let at = l.map(|c| r.line.nearest(flat(c)).0);
        let least = at.into_iter().fold(f64::INFINITY, f64::min);
        // The corners of a triangle are of its face, those of a cut one not.
        if cuts == 0 && least < away {
            return Told::Near;
        }
        // All of a triangle is within its longest side of a corner.
        if least >= need + longest(&l).1 {
            continue;
        }
        if least < need || cuts == CUTS {
            return Told::Doubt;
        }
        for half in halves(&l) {
            let (lo, hi) = seen(&half);
            open.push((half, lo, hi, cuts + 1));
        }
    }
    Told::Away
}

/// What two faces are to each other. Near in radius and height they may still
/// be on different sides of the axis: that is a doubt no finer look ends, so it
/// is told as near.
fn apart(a: &Area, b: &Area, away: f64) -> Told {
    if gap((a.lo, a.hi), (b.lo, b.hi)) >= away {
        return Told::Away;
    }
    if a.pieces.is_empty() || b.pieces.is_empty() {
        return Told::Doubt;
    }
    let near_b = |p: &&Piece| gap((p.lo, p.hi), (b.lo, b.hi)) < away + p.sag;
    let near_a = |p: &&Piece| gap((p.lo, p.hi), (a.lo, a.hi)) < away + p.sag;
    let of_b: Vec<&Piece> = b.pieces.iter().filter(near_a).collect();
    let mut told = Told::Away;
    for p in a.pieces.iter().filter(near_b) {
        for q in &of_b {
            match between(p, q, away) {
                Told::Away => {}
                Told::Doubt => told = Told::Doubt,
                Told::Near => return Told::Near,
            }
        }
        if told == Told::Doubt {
            break;
        }
    }
    told
}

fn between(p: &Piece, q: &Piece, away: f64) -> Told {
    let need = away + p.sag + q.sag;
    let mut open = vec![((p.l, p.lo, p.hi), (q.l, q.lo, q.hi), 0)];
    while let Some((x, y, cuts)) = open.pop() {
        if gap((x.1, x.2), (y.1, y.2)) >= need {
            continue;
        }
        let corners =
            x.0.iter()
                .flat_map(|c| y.0.map(|d| flat(*c).distance(flat(d))));
        let least = corners.fold(f64::INFINITY, f64::min);
        if cuts == 0 && least < away {
            return Told::Near;
        }
        if least < need || cuts == CUTS {
            return Told::Doubt;
        }
        let cut_first = longest(&x.0).1 >= longest(&y.0).1;
        for half in halves(if cut_first { &x.0 } else { &y.0 }) {
            let (lo, hi) = seen(&half);
            open.push(match cut_first {
                true => ((half, lo, hi), y, cuts + 1),
                false => (x, (half, lo, hi), cuts + 1),
            });
        }
    }
    Told::Away
}

/// The longest side of a triangle, from corner `k` to the next, and its length.
fn longest(l: &[DVec3; 3]) -> (usize, f64) {
    let side = |k: usize| (k, l[k].distance(l[(k + 1) % 3]));
    let longer = |a: (usize, f64), b: (usize, f64)| if b.1 > a.1 { b } else { a };
    longer(longer(side(0), side(1)), side(2))
}

fn halves(l: &[DVec3; 3]) -> [[DVec3; 3]; 2] {
    let k = longest(l).0;
    let (a, b, c) = (l[k], l[(k + 1) % 3], l[(k + 2) % 3]);
    let m = (a + b) / 2.0;
    [[a, m, c], [m, b, c]]
}

/// The least and most radius and height of a triangle.
fn seen(l: &[DVec3; 3]) -> (DVec2, DVec2) {
    let flat = l.map(|p| p.truncate());
    // The radius grows to every side: the most is at a corner.
    let most = flat.iter().map(|p| p.length()).fold(0.0, f64::max);
    let turn = |k: usize| flat[k].perp_dot(flat[(k + 1) % 3]);
    let turns = [turn(0), turn(1), turn(2)];
    let round = turns.iter().all(|t| *t >= 0.0) || turns.iter().all(|t| *t <= 0.0);
    let least = if round && turns.iter().any(|t| *t != 0.0) {
        0.0
    } else {
        let side = |k: usize| {
            let (a, d) = (flat[k], flat[(k + 1) % 3] - flat[k]);
            let t = (-a.dot(d) / d.length_squared().max(1e-300)).clamp(0.0, 1.0);
            (a + d * t).length()
        };
        side(0).min(side(1)).min(side(2))
    };
    let heights = l.map(|p| p.z);
    let low = heights.into_iter().fold(f64::INFINITY, f64::min);
    let high = heights.into_iter().fold(f64::NEG_INFINITY, f64::max);
    (DVec2::new(least, low), DVec2::new(most, high))
}
