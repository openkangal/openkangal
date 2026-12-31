// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where two parts meet between two places of a motion at which they do not
//! (docs/design/kinematics.md, "Between two steps").
//!
//! Two parts apart by a gap cannot have met before one of them has gone that
//! far as the other sees it, nor less far before the next step. So a stretch
//! is clear while the way in it is less than the two gaps together (B. Mirtich,
//! Impulse-based Dynamic Simulation of Rigid Body Systems, 1996, "conservative
//! advancement"); else its middle is looked at, and each half again. What
//! crosses by less than the band of a contact is no clash, which adds the band
//! at both ends: so parts that slide on each other come to an end too.

use glam::DVec3;
use kangal_kernel::transform::Transform;

/// The way is measured along chords between places; an arc between them is
/// longer, that of a quarter of a turn by a ninth. (A mechanism that goes out
/// and back between two of the places measured would escape.)
const ARC: f64 = 1.15;

/// So many places are looked at between two steps for one pair, then the
/// stretch is left open and told.
const MOST: usize = 96;

/// The two parts at a value of the command, each as it was moved from where
/// its box is told.
pub(super) type Placed = [Transform; 2];

/// Two parts to look at.
pub(super) struct Look<'a> {
    pub boxes: [(DVec3, DVec3); 2],
    /// What goes less deep is no clash, mm.
    pub band: f64,
    /// Where they are at a value.
    pub place: &'a dyn Fn(f64) -> Placed,
    /// How far they are apart, or less; 0 when they touch.
    pub gap: &'a dyn Fn(&Placed) -> f64,
    /// How deep they go into each other when they clash.
    pub depth: &'a dyn Fn(&Placed) -> Option<f64>,
}

/// What was found between two steps.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Seen {
    Clear,
    /// They clash at this value, by so much.
    Clash(f64, f64),
    /// Too many places to look at: nearer than can be told.
    Open,
}

/// The eight corners of a box.
fn corners((lo, hi): (DVec3, DVec3)) -> [DVec3; 8] {
    std::array::from_fn(|k| {
        let at = |axis: usize| if k >> axis & 1 == 0 { lo } else { hi }[axis];
        DVec3::new(at(0), at(1), at(2))
    })
}

/// A stretch of the command: its two ends, with the gap there once known.
struct Stretch {
    ends: [(f64, Placed, Option<f64>); 2],
}

impl Look<'_> {
    /// No point of the one goes farther between two places, as the other sees
    /// it: a point of a box moves no more than one of its corners does.
    fn way(&self, from: &Placed, to: &Placed) -> f64 {
        let seen = |mover: usize| {
            let by = |p: &Placed| p[mover].then(&p[1 - mover].inverse());
            let (a, b) = (by(from), by(to));
            let far = corners(self.boxes[mover]).map(|c| a.point(c).distance(b.point(c)));
            far.into_iter().fold(0.0, f64::max)
        };
        seen(0).min(seen(1))
    }

    /// The gap at a place: by the boxes alone when that is `enough`.
    fn apart(&self, p: &Placed, enough: f64) -> f64 {
        let seen = p[1].then(&p[0].inverse());
        let moved = corners(self.boxes[1]).map(|c| seen.point(c));
        let lo = moved.iter().copied().fold(DVec3::INFINITY, DVec3::min);
        let hi = moved.iter().copied().fold(DVec3::NEG_INFINITY, DVec3::max);
        let own = self.boxes[0];
        let gap = (lo - own.1).max(own.0 - hi).max(DVec3::ZERO).length();
        match gap >= enough {
            true => gap,
            false => (self.gap)(p).max(gap),
        }
    }

    /// Between two values at which they do not clash.
    pub fn between(&self, from: f64, to: f64) -> Seen {
        let end = |v: f64| (v, (self.place)(v), None);
        let mut left = vec![Stretch {
            ends: [end(from), end(to)],
        }];
        let mut looks = 0;
        while let Some(Stretch { ends: [a, b] }) = left.pop() {
            let at = |part: f64| a.0 + part * (b.0 - a.0);
            let [p, middle, q] = [0.25, 0.5, 0.75].map(|part| (self.place)(at(part)));
            let legs = [(&a.1, &p), (&p, &middle), (&middle, &q), (&q, &b.1)];
            let way = ARC * legs.iter().map(|(p, q)| self.way(p, q)).sum::<f64>();
            // The gaps together have to be as much as this.
            let need = way - 2.0 * self.band;
            if need <= 0.0 {
                continue;
            }
            let first = a.2.unwrap_or_else(|| self.apart(&a.1, need));
            if first >= need {
                continue;
            }
            let last = b.2.unwrap_or_else(|| self.apart(&b.1, need - first));
            if first + last >= need {
                continue;
            }
            if looks == MOST {
                return Seen::Open;
            }
            looks += 1;
            let v = at(0.5);
            if let Some(depth) = (self.depth)(&middle) {
                return Seen::Clash(v, depth);
            }
            // Each half with the gap of its outer end; that of the middle is
            // asked for when it is needed.
            let (outer, inner) = ((a.0, a.1, Some(first)), (b.0, b.1, Some(last)));
            left.push(Stretch {
                ends: [outer, (v, middle, None)],
            });
            left.push(Stretch {
                ends: [(v, middle, None), inner],
            });
        }
        Seen::Clear
    }
}

#[cfg(test)]
#[path = "between_tests.rs"]
mod tests;
