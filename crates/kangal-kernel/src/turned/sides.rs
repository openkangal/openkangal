// SPDX-License-Identifier: AGPL-3.0-or-later
//! Whether two bodies round one axis share a volume, when their areas stay away
//! from everything of the other. Bodies that do have a piece of the skin of one
//! inside the other, or are the same.

use super::image::{Area, Image};
use super::outline::Round;
use super::Profile;
use crate::boolean::Asked;
use crate::brep::Solid;
use crate::tol;
use glam::{DVec2, DVec3};
use std::cell::OnceCell;

/// The ways out tried from a place, as angles in the plane of radius and
/// height: never towards the axis, and along no line anybody draws. The first
/// two nearly along the axis: out of the bore of a disc.
const WAYS: [f64; 12] = [
    1.550_8, -1.550_8, 0.371_8, -0.533_1, 0.794_3, -1.012_7, 1.303_9, -1.411_3, 0.052_9, -0.187_3,
    1.107_1, -0.792_9,
];

/// A body, asked whether places are inside it.
pub(super) struct Side<'a> {
    solid: &'a Solid,
    profile: &'a Profile,
    /// Its other faces, as finely as they were looked at.
    areas: &'a Image,
    /// Made for the first place the rounds do not tell.
    asked: OnceCell<Option<Asked<'a>>>,
}

impl<'a> Side<'a> {
    pub fn new(solid: &'a Solid, profile: &'a Profile, areas: &'a Image) -> Side<'a> {
        Side {
            solid,
            profile,
            areas,
            asked: OnceCell::new(),
        }
    }

    /// Whether the circle of radius and height `q`, which meets no face of the
    /// body, is inside it. `None`: not known.
    fn holds(&self, q: DVec2) -> Option<bool> {
        let p = self.profile;
        if q.cmplt(p.lo).any() || q.cmpgt(p.hi).any() {
            return Some(false);
        }
        let mut told = Vec::new();
        for w in WAYS {
            match self.by_way(q, DVec2::from_angle(w)) {
                // A free way out is proof.
                Some(0) => return Some(false),
                Some(n) => told.push(n % 2 == 1),
                None => {}
            }
        }
        // One way may graze the end of a line: two have to agree, and none to
        // say otherwise.
        if told.len() > 1 && told.iter().all(|t| *t == told[0]) {
            return Some(told[0]);
        }
        // Making its faces ready takes seconds for a wheel of blades.
        let at = p.axis.to_world(DVec3::new(0.8 * q.x, 0.6 * q.x, q.y));
        let asked = self.asked.get_or_init(|| Asked::new(self.solid));
        asked.as_ref()?.contains(at)
    }

    /// How many rounds the ray from `q` goes through; `None` when it meets a
    /// face that does not go all the way round.
    fn by_way(&self, q: DVec2, way: DVec2) -> Option<usize> {
        // The box of a blade holds much that the blade does not reach: its
        // triangles tell.
        let hits = |a: &Area| {
            let mut pieces = a.pieces.iter();
            meets_box(q, way, a.lo, a.hi)
                && (a.pieces.is_empty()
                    || pieces.any(|p| meets_box(q, way, p.lo - p.sag, p.hi + p.sag)))
        };
        if self.areas.areas.iter().any(hits) {
            return None;
        }
        let mut all = 0;
        for r in &self.profile.rounds {
            let n = r.line.crossings(q, way);
            if n > 0 && !r.whole {
                return None;
            }
            all += n;
        }
        Some(all)
    }
}

/// Whether the ray from `q` goes through the box.
fn meets_box(q: DVec2, way: DVec2, lo: DVec2, hi: DVec2) -> bool {
    let (s, t) = ((lo - q) / way, (hi - q) / way);
    let (enter, leave) = (s.min(t).max_element(), s.max(t).min_element());
    enter.max(0.0) <= leave
}

/// Whether `a` and `b` surely share no volume.
pub(super) fn share_nothing(a: &Side, b: &Side) -> bool {
    rounds_outside(a, b) && rounds_outside(b, a) && loose_outside(a, b) && loose_outside(b, a)
}

/// Whether no round of `a` goes into `b`.
fn rounds_outside(a: &Side, b: &Side) -> bool {
    let others = &b.profile.rounds;
    a.profile.rounds.iter().all(|r| {
        // Between the places where it meets a round of the other, or comes to
        // the end of one lying on it, all of it is on one side.
        let mut cuts = vec![0.0, 1.0];
        for o in others {
            cuts.extend(r.line.meets(&o.line));
            cuts.extend(o.line.ends().map(|e| r.line.at_nearest(e)));
        }
        cuts.sort_by(f64::total_cmp);
        cuts.windows(2).all(|w| {
            let t = 0.5 * (w[0] + w[1]);
            // Too short to go in deeper than what counts as touching.
            let q = r.line.eval(t);
            if r.line.eval(w[0]).distance(q) <= tol::LINEAR {
                return true;
            }
            let on = |o: &&Round| o.line.nearest(q).0 <= tol::LINEAR;
            match others.iter().find(on) {
                // Lying on each other they have to face each other.
                Some(o) => out_of(r, q).dot(out_of(o, q)) < 0.0,
                None => b.holds(q) == Some(false),
            }
        })
    })
}

/// The way out of the material at `q`, on the line of `r`.
fn out_of(r: &Round, q: DVec2) -> DVec2 {
    let n = r.line.normal(r.line.at_nearest(q));
    if r.outwards {
        n
    } else {
        -n
    }
}

/// A shell of blades alone meets no round that tells where it is.
fn loose_outside(a: &Side, b: &Side) -> bool {
    a.profile.loose.iter().all(|q| b.holds(*q) == Some(false))
}
