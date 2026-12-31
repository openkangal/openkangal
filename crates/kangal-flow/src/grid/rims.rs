// SPDX-License-Identifier: AGPL-3.0-or-later
//! The walls with the rims of the openings in them.
//!
//! The skin of a part has a hole at each opening. Near the rim the nearest point of the
//! skin is the rim itself, and the side of the wall that ends there says nothing: where the
//! wall turns back from the rim, as at the tip of a tooth with an inlet on its flank, the
//! fluid before the inlet lies behind that wall, carried on. A point nearest to such a rim
//! is fluid: material there is only what lies beyond the opening, and that is cut off by it.

use super::layers::Reach;
use crate::region::{Nearest, Opening, Walls};
use glam::DVec3;

pub(super) struct Rims<'a> {
    walls: &'a dyn Walls,
    openings: Vec<Sides>,
    /// Flat cells along the walls: the cubes end above them.
    raised: Option<Reach>,
}

struct Sides {
    outward: DVec3,
    /// Around those that turn back.
    ball: (DVec3, f64),
    back: Vec<Side>,
}

/// A side of a rim where the wall turns back.
struct Side {
    ends: [DVec3; 2],
    /// Whether it goes on so past each end.
    on: [bool; 2],
    /// In the plane of the opening, square to the side and away from the opening.
    past: DVec3,
    /// Out of the fluid, of the wall that begins here.
    wall: DVec3,
}

impl<'a> Rims<'a> {
    pub fn new(walls: &'a dyn Walls, openings: &[Opening]) -> Self {
        Rims {
            walls,
            openings: openings.iter().map(|o| sides(walls, o)).collect(),
            raised: None,
        }
    }

    /// From now on the walls count as this much higher.
    pub fn raise(&mut self, by: Reach) {
        self.raised = Some(by);
    }

    pub fn raised(&self) -> Option<&Reach> {
        self.raised.as_ref()
    }

    /// Whether the wall turns back from the rim of an opening at this point of it.
    pub fn turns_back(&self, opening: usize, at: DVec3, near: f64) -> bool {
        (self.openings[opening].back.iter()).any(|s| s.nearest(at).0 <= near)
    }
}

impl Rims<'_> {
    /// The share of an opening in a piece of the skin of a cell at the tip of the material
    /// between the opening and a wall that turns back from its rim: a cell cuts the tip off,
    /// and what it closes with stands for a strip of the opening and a strip of the wall
    /// behind it. `None`: there is no such tip within `cell`.
    pub fn at_tip(&self, opening: usize, at: DVec3, area: DVec3, cell: f64) -> Option<f64> {
        let own = &self.openings[opening];
        if own.back.is_empty() || at.distance(own.ball.0) > own.ball.1 + cell {
            return None;
        }
        let near = (own.back.iter()).map(|s| (s, s.nearest(at).0));
        let (side, _) = near
            .filter(|(s, away)| *away <= cell && s.wall.dot(s.past).abs() > 0.3)
            .min_by(|a, b| a.1.total_cmp(&b.1))?;
        let outward = own.outward;
        let behind = (area.dot(side.past) / side.wall.dot(side.past)).max(0.0);
        let share = area.dot(outward) - behind * side.wall.dot(outward);
        Some(share.clamp(0.0, area.dot(outward).max(0.0)))
    }
}

impl Rims<'_> {
    /// The nearest point of the walls themselves, without the flat cells along them.
    pub fn bare(&self, p: DVec3) -> Nearest {
        let mut n = self.walls.nearest(p);
        if n.distance < 0.0 {
            let near = 1e-6 * n.distance.abs();
            let on = (self.openings.iter())
                .filter(|o| n.point.distance(o.ball.0) <= o.ball.1 * (1.0 + 1e-6) + near)
                .any(|o| {
                    o.back
                        .iter()
                        .any(|s| s.holds(n.point, near + 1e-6 * o.ball.1))
                });
            if on {
                n.distance = -n.distance;
            }
        }
        n
    }
}

impl Walls for Rims<'_> {
    fn nearest(&self, p: DVec3) -> Nearest {
        let mut n = self.bare(p);
        if let Some(raised) = &self.raised {
            n.distance = raised.level(&n);
        }
        n
    }

    fn bounds(&self) -> (DVec3, DVec3) {
        self.walls.bounds()
    }
}

impl Side {
    /// How far a point is, and where along the side.
    fn nearest(&self, p: DVec3) -> (f64, f64) {
        let [a, b] = self.ends;
        let along = b - a;
        let t = ((p - a).dot(along) / along.length_squared().max(1e-300)).clamp(0.0, 1.0);
        ((a + along * t).distance(p), t)
    }

    /// Whether a point of the skin lies on it, and not at an end where another wall begins.
    fn holds(&self, p: DVec3, near: f64) -> bool {
        let (away, t) = self.nearest(p);
        let ends = |k: usize| self.on[k] || self.ends[k].distance(p) > near;
        away <= near && ends(0) && ends(1) && (0.0..=1.0).contains(&t)
    }
}

fn sides(walls: &dyn Walls, o: &Opening) -> Sides {
    let far = (o.rim.iter().flatten()).map(|r| r.distance(o.through));
    let radius = far.fold(0.0, kangal_field::larger);
    let mut back = Vec::new();
    for rim in &o.rim {
        let n = rim.len();
        let turned: Vec<_> = (0..n)
            .map(|i| turned(walls, o, rim[i], rim[(i + 1) % n], radius))
            .collect();
        for (i, t) in turned.iter().enumerate() {
            let Some((past, wall)) = *t else { continue };
            back.push(Side {
                ends: [rim[i], rim[(i + 1) % n]],
                on: [turned[(i + n - 1) % n], turned[(i + 1) % n]].map(|t| t.is_some()),
                past,
                wall,
            });
        }
    }
    Sides {
        outward: o.outward,
        ball: (o.through, radius),
        back,
    }
}

/// The way past this side of a rim and the wall there out of the fluid, where there is fluid
/// beside the opening in its plane. An edge that two openings share is none: no wall ends
/// there.
fn turned(
    walls: &dyn Walls,
    o: &Opening,
    a: DVec3,
    b: DVec3,
    radius: f64,
) -> Option<(DVec3, DVec3)> {
    let along = b - a;
    let square = along.cross(o.outward).try_normalize()?;
    let middle = (a + b) * 0.5;
    if walls.nearest(middle).distance.abs() > 1e-3 * along.length() {
        return None;
    }
    let step = (1e-2 * radius).min(0.1 * along.length());
    // Out of the opening, not into it.
    let past = [square, -square]
        .into_iter()
        .find(|q| !within(o, middle + *q * step))?;
    if walls.nearest(middle + past * step).distance <= 0.05 * step {
        return None;
    }
    // Seen from beside it and from beyond the opening, where one point at least lies square
    // over the wall.
    let normal = |way: DVec3| {
        let q = middle + way.normalize() * step;
        let n = walls.nearest(q);
        let own = (n.point - middle).length() > 1e-3 * step && n.distance.abs() > 1e-6 * step;
        own.then(|| (n.point - q) / n.distance)
    };
    let wall = normal(past + o.outward)
        .or_else(|| normal(past))
        .or_else(|| normal(o.outward + past * 0.2))
        .unwrap_or(o.outward);
    Some((past, wall))
}

/// Whether a point of the plane lies within the rim.
fn within(o: &Opening, p: DVec3) -> bool {
    let x = o.outward.any_orthonormal_vector();
    let y = o.outward.cross(x);
    let mut inside = false;
    for rim in &o.rim {
        for (i, a) in rim.iter().enumerate() {
            let (a, b) = (*a - p, rim[(i + 1) % rim.len()] - p);
            let (ay, by) = (a.dot(y), b.dot(y));
            if (ay > 0.0) != (by > 0.0) && a.dot(x) + (b.dot(x) - a.dot(x)) * ay / (ay - by) > 0.0 {
                inside = !inside;
            }
        }
    }
    inside
}
