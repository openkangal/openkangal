// SPDX-License-Identifier: AGPL-3.0-or-later
//! One thickness for every place of a skin, for a picture of it
//! (docs/design/measure.md, "One number for every place").
//!
//! Beside a sharp outer edge the ball is stopped by the face round the corner
//! and tells how far the edge is, not how thick the wall is; on the narrow
//! top of a wall the way straight through tells its height. Where a face from
//! the side stops the ball, the lesser of the two walls that cross there is
//! taken: the one straight through, and the one behind the face that stopped
//! it. In the corner of two walls both of these run along a wall; there the
//! ball at the first place away from the edge that no face stops from the side
//! tells more, when it is less.

use super::{Walls, OPPOSITE};
use crate::brep::{EdgeId, FaceId};
use crate::solid_distance::Feature;
use glam::DVec3;

/// What touches the ball from more to the side than this (cosine to the
/// normal of the place, 60 degrees off opposite) is no other side of a wall.
/// The rounds at the foot of a rib touch a heap at about -0.75.
const SIDE: f64 = -0.5;

/// Steps away from an edge, each half as far again from it.
const WALKS: usize = 24;

/// The largest ball that touches a place.
struct Ball {
    size: f64,
    /// What stops it, when that is no other side of the wall.
    side: Option<Side>,
}

struct Side {
    at: DVec3,
    /// `None`: it is an edge.
    face: Option<FaceId>,
    /// Along the skin away from there, unit.
    away: DVec3,
}

impl Walls {
    /// Straight through at the place of face `f` nearest `p`, where a wall is.
    pub fn across_at(&self, f: FaceId, p: DVec3) -> Option<f64> {
        let uv = self.solid.faces.get(f)?.surface.project(p);
        let (from, inward, across, other) = self.across(f, uv)?;
        let there = &self.solid.faces[other];
        let to = there.surface.project(from + inward * across);
        (there.normal(to).dot(-inward) <= OPPOSITE).then_some(across)
    }

    /// The largest ball at that place; beside an outer edge the wall itself.
    pub fn ball_at(&self, f: FaceId, p: DVec3) -> Option<f64> {
        let ball = self.touching(f, p)?;
        let Some(side) = ball.side else {
            // It may fit up to the face across.
            return Some(ball.size);
        };
        let mut least = self.across_at(f, p);
        let mut take = |v: Option<f64>| {
            if let Some(v) = v {
                least = Some(least.map_or(v, |l| l.min(v)));
            }
            least
        };
        let on = side.face;
        let so_far = take(on.and_then(|g| self.across_at(g, side.at)));
        let so_far = take(self.away_from_edge(f, p, so_far));
        let least = take(on.and_then(|g| self.away_from_edge(g, side.at, so_far)));
        least.map(|l| l.max(ball.size))
    }

    /// The ball at the place of `f` nearest `p`.
    fn touching(&self, f: FaceId, p: DVec3) -> Option<Ball> {
        let uv = self.solid.faces.get(f)?.surface.project(p);
        let (from, inward, across, _) = self.across(f, uv)?;
        let size = self.ball(from, inward, across);
        let r = 0.5 * size;
        let free = |size| Some(Ball { size, side: None });
        if size >= across * (1.0 - 1e-9) {
            return free(self.across_at(f, p).unwrap_or(size));
        }
        let near = self.skin.nearest(from + inward * r * (1.0 - 1e-6));
        let at = self.stop(from, inward, r).unwrap_or(near.point);
        let to = (at - (from + inward * r)).normalize_or_zero();
        let away = -to.reject_from_normalized(inward).normalize_or_zero();
        if to.dot(-inward) <= SIDE {
            // Where the other side of the wall and a face from the side are
            // reached at nearly the same size, the ball may end at the side by
            // the hair that `stop` looks further: the other side tells.
            let q = at - from;
            // The diameter of the ball through `from` and `at`.
            let wall = q.length_squared() / q.dot(inward);
            return free(size.max(wall).min(across));
        }
        if away == DVec3::ZERO {
            return free(size);
        }
        let face = match self.skin.nearest(at).feature {
            Feature::Face(g) => Some(g),
            Feature::Edge(e) => {
                if let Some(wall) = self.behind_inner_edge(e, at, to) {
                    return free(size.max(wall).min(across));
                }
                None
            }
        };
        let side = Some(Side { at, face, away });
        Some(Ball { size, side })
    }

    /// The lesser wall behind the faces of the edge `e` that a ball touches at
    /// `at`, towards `to`; `None` where the edge is smooth.
    ///
    /// Decision: only an edge that reaches into the material is touched
    /// otherwise than square to a face, and such an edge is the other side of
    /// a wall, not a face round the corner. At the foot of a box the way
    /// straight through runs along the whole floor and told its length.
    fn behind_inner_edge(&self, e: EdgeId, at: DVec3, to: DVec3) -> Option<f64> {
        let faces = self.skin.edge_faces(e);
        let square = |g: &FaceId| {
            let face = &self.solid.faces[*g];
            face.normal(face.surface.project(at)).dot(to) > 1.0 - 1e-6
        };
        if faces.iter().any(square) {
            return None;
        }
        let walls = faces.iter().filter_map(|g| self.across_at(*g, at));
        walls.reduce(f64::min)
    }

    /// The ball at the first place of `f` from `p` away from the edge where no
    /// face from the side stops it: near the corner of two walls both ways
    /// straight through run along a wall. `None` where there is no such place
    /// or the balls grow to `enough` before.
    fn away_from_edge(&self, f: FaceId, p: DVec3, enough: Option<f64>) -> Option<f64> {
        let mut at = p;
        let mut before: Option<(DVec3, DVec3)> = None;
        for _ in 0..WALKS {
            let ball = self.touching(f, at)?;
            if enough.is_some_and(|e| ball.size >= e) {
                return None;
            }
            let Some(side) = ball.side else {
                let mut size = ball.size;
                let Some((mut stopped, _)) = before else {
                    return Some(size);
                };
                // Not past the first such place, where the wall may be another.
                for _ in 0..4 {
                    let middle = 0.5 * (stopped + at);
                    match self.touching(f, middle)? {
                        Ball { side: Some(_), .. } => stopped = middle,
                        free => (at, size) = (middle, free.size),
                    }
                }
                return Some(size);
            };
            // From the other side now: the face is narrow.
            if before.is_some_and(|(_, way)| way.dot(side.away) < -0.5) {
                return None;
            }
            before = Some((at, side.away));
            let surface = &self.solid.faces.get(f)?.surface;
            let uv = surface.project(at + side.away * (0.25 * ball.size));
            if !self.skin.face_has(f, uv) {
                return None;
            }
            at = surface.eval(uv);
        }
        None
    }

    /// Where a slightly larger ball at `from` leaves the material: beside
    /// `from` itself on a face rounder than the ball.
    fn stop(&self, from: DVec3, inward: DVec3, r: f64) -> Option<DVec3> {
        let more = r * (1.0 + 1e-4);
        let near = self.skin.nearest(from + inward * more);
        (near.distance < more).then_some(near.point)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boolean::{subtract, unite};
    use crate::brep::Solid;
    use crate::geom::Frame;
    use crate::primitive::make_box;

    fn slab(lo: [f64; 3], size: [f64; 3]) -> Solid {
        let frame = Frame {
            origin: DVec3::from_array(lo),
            ..Frame::WORLD
        };
        make_box(&frame, size[0], size[1], size[2]).unwrap()
    }

    fn face(s: &Solid, p: DVec3) -> FaceId {
        let off = |f: &usize| s.faces[*f].surface.closest(p).1.distance(p);
        let all = 0..s.faces.len();
        all.min_by(|a, b| off(a).total_cmp(&off(b))).unwrap()
    }

    fn close(got: Option<f64>, want: f64) {
        let got = got.expect("a wall");
        assert!((got - want).abs() < 1e-6, "{got} {want}");
    }

    #[test]
    fn a_plate_is_as_thick_at_its_edge_as_in_its_middle() {
        let plate = slab([0.0; 3], [60.0, 40.0, 2.0]);
        let walls = Walls::new(&plate).unwrap();
        let top = DVec3::new(0.5, 20.0, 2.0);
        let f = face(&plate, top);
        // The bare ball is stopped by the narrow side.
        assert!((walls.at(f, top).unwrap().ball - 1.0).abs() < 1e-6);
        close(walls.ball_at(f, top), 2.0);
        // On the narrow side the way through is the whole plate.
        let side = DVec3::new(0.0, 20.0, 0.7);
        let f = face(&plate, side);
        close(walls.ball_at(f, side), 2.0);
        close(walls.across_at(f, side), 60.0);
    }

    /// Floor 2 and a rib of 1.2 without rounds: the ball under the rib
    /// touches both edges, `rho = ((t/2)^2 + s^2) / (2 s)`.
    #[test]
    fn the_heap_under_a_rib_is_thicker_than_the_floor() {
        let floor = slab([0.0; 3], [40.0, 40.0, 2.0]);
        let rib = slab([19.4, 0.0, 1.0], [1.2, 40.0, 13.0]);
        let part = unite(&floor, &rib).unwrap();
        let part = part.solid().unwrap();
        let walls = Walls::new(part).unwrap();
        let under = DVec3::new(20.0, 20.0, 0.0);
        let bottom = face(part, under);
        close(walls.ball_at(bottom, under), (0.36 + 4.0) / 2.0);
        close(walls.ball_at(bottom, DVec3::new(5.0, 20.0, 0.0)), 2.0);
        let on_rib = DVec3::new(19.4, 20.0, 8.0);
        close(walls.ball_at(face(part, on_rib), on_rib), 1.2);
    }

    #[test]
    fn a_box_has_the_thickness_of_its_walls_and_of_its_floor() {
        let outer = slab([0.0; 3], [60.0, 40.0, 25.0]);
        let room = slab([2.0, 2.0, 3.0], [56.0, 36.0, 30.0]);
        let open = subtract(&outer, &room).unwrap();
        let open = open.solid().unwrap();
        let walls = Walls::new(open).unwrap();
        for (p, want) in [
            // The rim, near its edge and in its middle.
            (DVec3::new(0.3, 20.0, 25.0), 2.0),
            (DVec3::new(1.0, 20.0, 25.0), 2.0),
            (DVec3::new(0.0, 20.0, 24.8), 2.0),
            (DVec3::new(30.0, 20.0, 3.0), 3.0),
            // Where the ball reaches the rim and the inner side at once.
            (DVec3::new(0.0, 20.0, 24.0 + 3e-5), 2.0),
            (DVec3::new(0.0, 20.0, 24.0 - 3e-5), 2.0),
            (DVec3::new(1.0 - 3e-5, 20.0, 25.0), 2.0),
            // The floor from below.
            (DVec3::new(20.0, 20.0, 0.0), 3.0),
            // Beside the foot the ball reaches its inner edge, 2 in and 1.4 up:
            // 2 + 1.4^2 / 2, not the 60 along the floor.
            (DVec3::new(0.0, 20.0, 1.6), 2.98),
            // On the rim beside the upright inner edge: the wall, not the ball
            // of 1 that this edge stops.
            (DVec3::new(58.05, 1.5, 25.0), 2.0),
        ] {
            close(walls.ball_at(face(open, p), p), want);
        }
        // In the corner of two walls of 2: not the 60 along one of them. The
        // ball that touches both outer faces and the inner edge has the radius
        // 2 (2 - sqrt 2) = 1.1716.
        for p in [
            DVec3::new(0.0, 0.5, 14.0),
            DVec3::new(0.7, 0.0, 14.0),
            DVec3::new(0.5, 0.6, 25.0),
        ] {
            let got = walls.ball_at(face(open, p), p).expect("a wall");
            assert!((1.99..2.35).contains(&got), "{p} {got}");
        }
    }
}
