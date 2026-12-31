// SPDX-License-Identifier: AGPL-3.0-or-later
//! On which side of the openings a point lies.
//!
//! An opening is a flat face with a rim, not an endless plane: carried on beyond its rim
//! it may run through fluid, as at teeth where each has a slanted inlet. So each crossing
//! of the lines gets one number, how far it lies before the nearest opening, and the cells
//! are cut where that number, linear between the crossings, is zero. All cells round a
//! crossing see the same number: no gap can be left between them, whatever the openings
//! look like. Before a single opening the number is the way to its plane, so it is met
//! exactly; at an edge between two openings the corner is cut off within a cell.

use super::halving::Halved;
use super::rims::Rims;
use crate::region::{Opening, Walls};
use glam::DVec3;

pub(super) struct Closing<'a> {
    openings: &'a [Opening],
    walls: &'a Rims<'a>,
    /// Around the rim of each.
    balls: Vec<(DVec3, f64)>,
    fine: f64,
    /// So far beside and behind an opening everything counts as beyond it: farther than
    /// from any corner of a cell to another.
    reach: f64,
}

/// The nearest point of an opening.
struct Foot {
    /// Before the plane, negative beyond it.
    before: f64,
    /// Along the plane, zero within the rim.
    aside: f64,
    at: DVec3,
    /// The nearest point of the rim.
    rim: DVec3,
}

impl Foot {
    fn away(&self) -> f64 {
        self.before.hypot(self.aside)
    }
}

impl<'a> Closing<'a> {
    /// For the cells of `halved`, with the size of the smallest.
    pub fn of(openings: &'a [Opening], walls: &'a Rims<'a>, halved: &Halved) -> (Self, f64) {
        let sizes = || halved.cells.iter().map(|k| halved.extent(*k).1);
        let fine = sizes()
            .map(|s| s.min_element())
            .fold(f64::INFINITY, f64::min);
        let widest = sizes().map(|s| s.length()).fold(0.0, kangal_field::larger);
        (Closing::new(openings, walls, fine, widest), fine)
    }

    /// `fine`, `widest`: the smallest cell at a wall, and the largest from corner to corner.
    fn new(openings: &'a [Opening], walls: &'a Rims<'a>, fine: f64, widest: f64) -> Self {
        let ball = |o: &Opening| {
            let far = o.rim.iter().flatten().map(|r| r.distance(o.through));
            (o.through, far.fold(0.0, kangal_field::larger))
        };
        Closing {
            balls: openings.iter().map(ball).collect(),
            openings,
            walls,
            fine,
            reach: 1.01 * widest,
        }
    }

    /// Those with a point within `far` of this one, perhaps.
    fn about(&self, p: DVec3, far: f64) -> impl Iterator<Item = &'a Opening> + '_ {
        (self.openings.iter().zip(&self.balls))
            .filter(move |(_, (middle, radius))| {
                p.distance_squared(*middle) <= (radius + far).powi(2)
            })
            .map(|(o, _)| o)
    }

    /// Whether the corners of a cell around `middle` have to be asked.
    pub fn near(&self, middle: DVec3, half: f64) -> bool {
        let far = half + self.reach;
        self.about(middle, 2.0 * far).any(|o| {
            let f = foot(o, middle);
            f.before.abs() <= far && f.aside <= far
        })
    }

    /// How far a point lies before the nearest opening, negative beyond it.
    pub fn before(&self, p: DVec3) -> f64 {
        let reach = self.reach;
        let nearest = self
            .about(p, 2.0 * reach)
            .map(|o| (o, foot(o, p)))
            .filter(|(_, f)| f.before.abs() <= reach && f.aside <= reach)
            .min_by(|a, b| a.1.away().total_cmp(&b.1.away()));
        let Some((own, f)) = nearest else {
            return if self.behind(p) { -reach } else { reach };
        };
        let v = if f.aside <= 1e-9 * self.fine {
            f.before
        } else {
            self.beside(own, p, &f)
        };
        if v.abs() < 1e-9 * self.fine {
            0.0
        } else if v < 0.0 && self.apart(p, f.at) {
            reach
        } else {
            v
        }
    }

    /// For a point in the material behind an opening, nearer to it than the `deep` to any
    /// wall: the place before the opening. The opening ends the fluid there, and the wall
    /// behind it must not do so earlier.
    pub fn before_it(&self, p: DVec3, deep: f64) -> Option<DVec3> {
        self.about(p, deep).find_map(|o| {
            let f = foot(o, p);
            let own = f.aside < 1e-6 * self.fine && f.before <= 0.0 && -f.before < deep;
            own.then(|| f.at - o.outward * self.fine)
        })
    }

    /// Whether a point lies behind an opening, however far, and no wall but the rim is near:
    /// there the walls do not tell that the region has ended.
    pub fn behind(&self, p: DVec3) -> bool {
        if self.openings.is_empty() {
            return false;
        }
        let n = self.walls.nearest(p);
        n.distance > 0.0
            && self.about(n.point, self.fine).any(|o| {
                let near = 1e-6 * self.fine;
                let (rim, own) = (foot(o, n.point), foot(o, p));
                rim.away() < near
                    && own.before < 0.0
                    && (own.aside < near || !self.turns_back(o, n.point))
            })
    }

    /// Whether a wall stands between a point of the fluid and an opening: behind a thin
    /// tooth with an inlet on the other side nothing is to be closed.
    fn apart(&self, p: DVec3, at: DVec3) -> bool {
        let n = self.walls.nearest(p);
        n.distance > 1e-6 * self.fine
            && self.over(n.point).abs() > 1e-6 * self.fine
            && (at - n.point).dot(p - n.point) < 0.0
    }

    /// The same for a point beside the rim: it depends on what goes on there.
    fn beside(&self, own: &Opening, p: DVec3, f: &Foot) -> f64 {
        let step = 0.1 * self.fine;
        let away = (p + own.outward * f.before - f.at) / f.aside * step;
        let mut shared = false;
        let mut out = f.before;
        for o in self.about(f.at, self.fine) {
            let there = foot(o, f.at);
            if std::ptr::eq(o, own) || there.away() > 1e-3 * self.fine {
                continue;
            }
            shared = true;
            let other = (o.through - p).dot(o.outward);
            // Is this opening before the other one, as at an outer corner of the fluid?
            out = if (o.through - (f.at - away)).dot(o.outward) > 0.0 {
                out.min(other)
            } else {
                out.max(other)
            };
        }
        // A wall that turns back from the rim leaves fluid beside the opening.
        if !shared && self.turns_back(own, f.at) {
            return f.away();
        }
        out
    }

    /// Whether a wall that ends at an opening close to this point is to be taken as if it
    /// went straight on: where to ask for it instead, and the way from there to the point.
    /// Not where the wall turns back from the rim: there it stands beside the point itself.
    pub fn inwards(&self, p: DVec3) -> Option<(DVec3, DVec3)> {
        let near = (self.about(p, 4.0 * self.fine))
            .map(|o| (o, foot(o, p)))
            .filter(|(_, f)| f.before.abs() < self.fine && f.aside <= 2.0 * self.fine)
            .min_by(|a, b| a.1.away().total_cmp(&b.1.away()));
        let (o, f) = near?;
        (!self.turns_back(o, f.rim)).then(|| {
            let way = o.outward * (self.fine - f.before);
            (p - way, way)
        })
    }

    fn turns_back(&self, o: &Opening, at: DVec3) -> bool {
        let number = self.openings.iter().position(|x| std::ptr::eq(x, o));
        number.is_some_and(|i| self.walls.turns_back(i, at, 1e-3 * self.fine))
    }

    /// The opening at a tip of the material, and its share of a piece of the skin of a cell
    /// there.
    pub fn at_tip(&self, at: DVec3, area: DVec3, cell: f64) -> Option<(u32, DVec3)> {
        (self.about(at, cell))
            .filter_map(|o| {
                let number = self.openings.iter().position(|x| std::ptr::eq(x, o))?;
                let share = self.walls.at_tip(number, at, area, cell)?;
                Some((o, share))
            })
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(o, share)| (o.id, o.outward * share))
    }

    /// Another opening within a cell of a piece that lies on this one.
    pub fn other(&self, own: u32, at: DVec3, area: DVec3, cell: f64) -> Option<u32> {
        (self.about(at, cell))
            .filter(|o| o.id != own && area.dot(o.outward) > 0.0)
            .map(|o| (o.id, foot(o, at).away()))
            .filter(|(_, away)| *away <= cell)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(id, _)| id)
    }

    /// How far before the plane of the nearest opening a point lies.
    pub fn over(&self, p: DVec3) -> f64 {
        let all = self.about(p, 4.0 * self.fine).map(|o| foot(o, p));
        all.min_by(|a, b| a.away().total_cmp(&b.away()))
            .map_or(f64::INFINITY, |f| f.before)
    }

    /// The opening a piece of the skin of a cell lies on, if any: `None` where the cells
    /// were closed beside one, or on a wall that goes on from the rim nearly as flat as
    /// the opening.
    pub fn whose(&self, at: DVec3, area: DVec3, cell: f64) -> Option<u32> {
        (self.about(at, cell))
            .filter(|o| area.dot(o.outward) > 0.5 * area.length())
            .map(|o| (o.id, foot(o, at).away()))
            .filter(|(_, away)| *away <= 0.5 * cell)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .filter(|(_, away)| {
                let wall = self.walls.nearest(at).distance.abs();
                !(1e-3 * away..0.5 * away).contains(&wall)
            })
            .map(|(id, _)| id)
    }
}

fn foot(o: &Opening, p: DVec3) -> Foot {
    let before = (o.through - p).dot(o.outward);
    let flat = p + o.outward * before;
    let x = o.outward.any_orthonormal_vector();
    let y = o.outward.cross(x);
    let mut inside = false;
    let mut near = (f64::INFINITY, flat);
    for rim in &o.rim {
        for (i, a) in rim.iter().enumerate() {
            let b = rim[(i + 1) % rim.len()];
            let along = b - *a;
            let t = ((flat - *a).dot(along) / along.length_squared().max(1e-300)).clamp(0.0, 1.0);
            let q = *a + along * t;
            let away = q.distance(flat);
            if away < near.0 {
                near = (away, q);
            }
            let (ay, by) = ((*a - flat).dot(y), (b - flat).dot(y));
            if (ay > 0.0) != (by > 0.0) {
                let (ax, bx) = ((*a - flat).dot(x), (b - flat).dot(x));
                if ax + (bx - ax) * ay / (ay - by) > 0.0 {
                    inside = !inside;
                }
            }
        }
    }
    let (aside, at) = if inside { (0.0, flat) } else { near };
    Foot {
        before,
        aside,
        at,
        rim: near.1,
    }
}
