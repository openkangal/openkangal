// SPDX-License-Identifier: AGPL-3.0-or-later
//! The thickness of a wall at a place of a face (docs/design/measure.md,
//! "Wall thickness"), on the exact faces.
//!
//! Two readings, which are the same where the sides of the wall are parallel:
//!
//! - **across**: straight through the material against the normal of the face,
//!   to the first face met;
//! - **ball**: the diameter of the largest ball inside the material that
//!   touches the face at the place. A ball that touches at `p` with the inward
//!   normal `d` and just reaches another point `q` of the skin has the radius
//!   `|q − p|² / (2 (q − p)·d)`. Starting from the ball across the wall, the
//!   nearest point of the skin to its middle gives the next, smaller one,
//!   until none lies inside.

mod reading;

use crate::brep::{BodyKind, FaceId, Solid};
use crate::interrupt;
use crate::solid_distance::SolidDistance;
use crate::surface::Surface;
use glam::{DVec2, DVec3};

/// A wall at one place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wall {
    /// The place on the face, and the one across.
    pub from: DVec3,
    pub to: DVec3,
    /// The distance between them.
    pub across: f64,
    /// The diameter of the largest ball that touches the face there; never
    /// more than `across`.
    pub ball: f64,
    /// The face across.
    pub other: FaceId,
    /// `across` is a closed form: both sides are planes, cylinders, cones,
    /// spheres or tori.
    pub exact: bool,
}

/// Two faces are the sides of a wall when their outward normals differ from
/// opposite by less than this (a cosine): the sides of a sharp wedge are no
/// wall, or the least one of every face with a sharp edge would be 0.
const OPPOSITE: f64 = -0.8;

/// A solid prepared to have its walls measured.
#[derive(Debug)]
pub struct Walls {
    solid: Solid,
    skin: SolidDistance,
}

impl Walls {
    /// `None` for a body without an inside, or one that is not valid.
    pub fn new(solid: &Solid) -> Option<Walls> {
        if solid.kind() != Some(BodyKind::Solid) {
            return None;
        }
        Some(Walls {
            skin: SolidDistance::new(solid).ok()?,
            solid: solid.clone(),
        })
    }

    /// Whether these are the walls of `solid`.
    pub fn of(&self, solid: &Solid) -> bool {
        self.solid == *solid
    }

    /// The wall at the place of face `f` nearest `p`. `None` where the way
    /// across meets nothing or could not be followed.
    pub fn at(&self, f: FaceId, p: DVec3) -> Option<Wall> {
        let uv = self.solid.faces.get(f)?.surface.project(p);
        let (from, inward, across, other) = self.across(f, uv)?;
        Some(Wall {
            from,
            to: from + inward * across,
            across,
            ball: self.ball(from, inward, across),
            other,
            exact: [f, other].iter().all(|&f| {
                let free = |s: &Surface| {
                    matches!(
                        s,
                        Surface::Bspline(_) | Surface::Sweep(_) | Surface::Extrusion(_)
                    )
                };
                !free(&self.solid.faces[f].surface)
            }),
        })
    }

    /// The place, the way in, how far it is across and the face there.
    fn across(&self, f: FaceId, uv: DVec2) -> Option<(DVec3, DVec3, f64, FaceId)> {
        let face = self.solid.faces.get(f)?;
        let (from, inward) = (face.surface.eval(uv), -face.normal(uv));
        if !inward.is_finite() || inward.length() < 0.5 {
            return None;
        }
        let (across, other) = self.skin.first_crossing(from, inward).ok()??;
        Some((from, inward, across, other))
    }

    /// [`Wall::ball`]: every step gives a smaller ball or ends.
    fn ball(&self, p: DVec3, inward: DVec3, across: f64) -> f64 {
        let mut r = 0.5 * across;
        // What rounding may take off the distance to `p` itself.
        let blur = 1e-10 * (1.0 + p.abs().max_element());
        for _ in 0..200 {
            let near = self.skin.nearest(p + inward * r);
            if near.distance >= r - blur {
                break;
            }
            let q = near.point - p;
            let deep = q.dot(inward);
            if deep <= 1e-9 * q.length() {
                break;
            }
            let next = q.length_squared() / (2.0 * deep);
            if next >= r * (1.0 - 1e-12) {
                break;
            }
            r = next;
        }
        2.0 * r
    }

    /// How far it is across at `uv`, where that is a wall.
    fn wall(&self, f: FaceId, uv: DVec2) -> Option<f64> {
        if !self.skin.face_has(f, uv) {
            return None;
        }
        let (from, inward, across, other) = self.across(f, uv)?;
        let there = &self.solid.faces[other];
        let to = there.surface.project(from + inward * across);
        (there.normal(to).dot(-inward) <= OPPOSITE).then_some(across)
    }

    /// The thinnest wall behind face `f`: looked for over a grid of places,
    /// then closer and closer round the thinnest of them. What is thin only
    /// between two places of the grid may be missed. `None` where no place
    /// has a wall, or when the search was stopped.
    pub fn least(&self, f: FaceId) -> Option<Wall> {
        let [lo, hi] = self.skin.face_bounds(f)?;
        let free = matches!(
            self.solid.faces.get(f)?.surface,
            Surface::Bspline(_) | Surface::Sweep(_)
        );
        let n = if free { 16 } else { 32 };
        let mut step = (hi - lo) / n as f64;
        let mut best: Option<(f64, DVec2)> = None;
        let look = |uv: DVec2, best: &mut Option<(f64, DVec2)>| {
            let thin = self.wall(f, uv);
            let than = best.map_or(f64::INFINITY, |b| b.0 * (1.0 - 1e-12));
            match thin.filter(|t| *t < than) {
                Some(t) => {
                    *best = Some((t, uv));
                    true
                }
                None => false,
            }
        };
        for i in 0..n {
            for j in 0..n {
                if interrupt::poll() {
                    return None;
                }
                let cell = DVec2::new(i as f64 + 0.5, j as f64 + 0.5);
                look(lo + step * cell, &mut best);
            }
        }
        // Halving 40 times takes a step far below what is shown.
        for _ in 0..40 {
            for _ in 0..n {
                if interrupt::poll() {
                    return None;
                }
                let (_, at) = best?;
                let ways = [DVec2::X, -DVec2::X, DVec2::Y, -DVec2::Y];
                let mut moved = false;
                for way in ways {
                    let to = (at + way * step).clamp(lo, hi);
                    moved |= to != at && look(to, &mut best);
                }
                if !moved {
                    break;
                }
            }
            step *= 0.5;
        }
        let (_, uv) = best?;
        self.at(f, self.solid.faces[f].surface.eval(uv))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boolean::subtract;
    use crate::geom::{Frame, Plane};
    use crate::primitive::{make_box, make_cylinder};
    use crate::prism::prism;
    use crate::profile::{Loop, Region};

    fn face(s: &Solid, p: DVec3) -> FaceId {
        (0..s.faces.len())
            .min_by(|&a, &b| {
                let off = |f: usize| s.faces[f].surface.closest(p).1.distance(p);
                off(a).total_cmp(&off(b))
            })
            .unwrap()
    }

    fn close(got: f64, want: f64) {
        assert!((got - want).abs() < 1e-6, "{got} {want}");
    }

    #[test]
    fn a_tube_is_as_thick_as_its_radii_differ() {
        let tube = subtract(
            &make_cylinder(&Frame::WORLD, 20.0, 60.0).unwrap(),
            &make_cylinder(
                &Frame {
                    origin: DVec3::new(0.0, 0.0, -1.0),
                    ..Frame::WORLD
                },
                16.0,
                62.0,
            )
            .unwrap(),
        )
        .unwrap();
        let tube = tube.solid().unwrap();
        let walls = Walls::new(tube).unwrap();
        for p in [DVec3::new(12.0, 16.0, 30.0), DVec3::new(0.0, -16.0, 25.0)] {
            let w = walls.at(face(tube, p), p).unwrap();
            close(w.across, 4.0);
            close(w.ball, 4.0);
            close(w.from.distance(p), 0.0);
        }
        let outer = face(tube, DVec3::new(20.0, 0.0, 30.0));
        close(walls.least(outer).unwrap().across, 4.0);
    }

    /// A plate whose top leans by 10 degrees: at the distance `x` from the
    /// line where the sides would meet it is `x tan 10°` across, and the ball
    /// between them has the diameter `2 x tan 5°`.
    #[test]
    fn a_leaning_side_tells_the_ball_from_the_way_across() {
        let lean = 10f64.to_radians();
        let high = |x: f64| x * lean.tan();
        let outline = [
            DVec2::new(40.0, 0.0),
            DVec2::new(140.0, 0.0),
            DVec2::new(140.0, high(140.0)),
            DVec2::new(40.0, high(40.0)),
        ];
        let region = Region {
            outer: Loop::polygon(outline.to_vec(), vec![0, 1, 2, 3]),
            holes: Vec::new(),
        };
        // Seen along -Y: x to the right, z up.
        let plane = Plane {
            origin: DVec3::ZERO,
            x: DVec3::X,
            y: DVec3::Z,
        };
        let (plate, _) = prism(&plane, &[region], -40.0, 40.0);
        let walls = Walls::new(&plate).unwrap();
        let p = DVec3::new(90.0, 0.0, 0.0);
        let bottom = face(&plate, p);
        let w = walls.at(bottom, p).unwrap();
        close(w.across, high(90.0));
        close(w.ball, 2.0 * 90.0 * (0.5 * lean).tan());
        // The thinnest place is the low end.
        close(walls.least(bottom).unwrap().across, high(40.0));
    }

    #[test]
    fn a_ball_near_a_corner_is_held_by_the_side() {
        let b = make_box(&Frame::WORLD, 50.0, 50.0, 20.0).unwrap();
        let walls = Walls::new(&b).unwrap();
        let p = DVec3::new(3.0, 25.0, 0.0);
        let w = walls.at(face(&b, p), p).unwrap();
        close(w.across, 20.0);
        close(w.ball, 6.0);
    }

    /// A tube whose bore stands 4 beside its middle: 6 at the thin side, 14 at
    /// the thick one; elsewhere the way across and the ball differ. (Straight
    /// across from outside: `R - e cos a - sqrt(b^2 - e^2 sin^2 a)`.)
    #[test]
    fn a_tube_with_its_bore_beside_the_middle() {
        let at = |x: f64, z: f64| Frame {
            origin: DVec3::new(x, 0.0, z),
            ..Frame::WORLD
        };
        let tube = subtract(
            &make_cylinder(&at(0.0, 0.0), 25.0, 80.0).unwrap(),
            &make_cylinder(&at(4.0, -1.0), 15.0, 82.0).unwrap(),
        )
        .unwrap();
        let tube = tube.solid().unwrap();
        let walls = Walls::new(tube).unwrap();
        let place = |x: f64, r: f64, angle: f64| {
            let (s, c) = angle.to_radians().sin_cos();
            DVec3::new(x + r * c, r * s, 40.0)
        };
        let outer = face(tube, place(0.0, 25.0, 180.0));
        let bore = face(tube, place(4.0, 15.0, 180.0));
        for (f, (x, r), angle, across, ball) in [
            (outer, (0.0, 25.0), 0.0, 6.0, 6.0),
            (outer, (0.0, 25.0), 180.0, 14.0, 14.0),
            (outer, (0.0, 25.0), 60.0, 8.405480, 8.315789),
            (outer, (0.0, 25.0), 90.0, 10.543168, 10.4),
            (bore, (4.0, 15.0), 60.0, 7.758837, 7.714286),
            (bore, (4.0, 15.0), 90.0, 9.677925, 9.6),
        ] {
            let w = walls.at(f, place(x, r, angle)).unwrap();
            close(w.across, across);
            close(w.ball, ball);
        }
        for f in [outer, bore] {
            let least = walls.least(f).unwrap();
            assert!((least.across - 6.0).abs() < 1e-5, "{least:?}");
        }
    }

    /// A bore of radius 8 across a block, 20 under its top. Beside it the way
    /// across misses the bore and goes through the block; the ball does not.
    #[test]
    fn a_bore_across_a_block_seen_from_the_top() {
        let corner = Frame {
            origin: DVec3::new(-60.0, -60.0, 0.0),
            ..Frame::WORLD
        };
        let along = Frame {
            origin: DVec3::new(0.0, -61.0, 25.0),
            x: DVec3::Z,
            y: DVec3::X,
            z: DVec3::Y,
        };
        let block = subtract(
            &make_box(&corner, 120.0, 120.0, 45.0).unwrap(),
            &make_cylinder(&along, 8.0, 122.0).unwrap(),
        )
        .unwrap();
        let block = block.solid().unwrap();
        let walls = Walls::new(block).unwrap();
        for (s, across, ball) in [
            (0.0, 12.0, 12.0),
            (5.0, 13.755002, 12.892857),
            (7.9, 18.739048, 14.228929),
            (9.0, 45.0, 14.892857),
        ] {
            let p = DVec3::new(s, 0.0, 45.0);
            let w = walls.at(face(block, p), p).unwrap();
            close(w.across, across);
            close(w.ball, ball);
        }
    }
}
