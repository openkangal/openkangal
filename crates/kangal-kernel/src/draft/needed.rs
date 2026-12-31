// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which walls of a part have to lean before it leaves a mould that opens
//! along a direction (docs/design/draft_angle.md, "All walls that need it").

use super::tangent_at;
use crate::brep::{FaceId, Solid};
use crate::solid_distance::SolidDistance;
use crate::surface::Surface;
use glam::DVec3;

/// A wall that leans as much as wanted, less this (0.01 degrees), is left
/// alone: made by a draft of that angle, it would come and go by rounding.
const NEAR: f64 = 1.745e-4;
/// A face square to the pull this nearly stands along it (sine).
const ALONG: f64 = 1e-4;
/// Places looked at on a face, about.
const PLACES: usize = 32;

/// The faces of a part by what a pull along one direction asks of them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Needed {
    /// They have to lean for the pull itself: free that way, or both ways.
    pub along: Vec<FaceId>,
    /// They are free only against it, and lean for that.
    pub against: Vec<FaceId>,
    /// Only a part of them leans too little: they need a parting line or a
    /// cut, no turning.
    pub partly: Vec<FaceId>,
    /// Neither way out is free: turning them does not help.
    pub hidden: Vec<FaceId>,
}

/// The walls of `solid` that lean less than `wanted` (radians) to `pull`.
/// `None` when the solid cannot be measured.
pub fn needed(solid: &Solid, pull: DVec3, wanted: f64) -> Option<Needed> {
    let pull = pull.try_normalize()?;
    let skin = SolidDistance::new(solid).ok()?;
    let (lo, hi) = skin.bounds();
    let off = 1e-6 * hi.distance(lo);
    let mut out = Needed::default();
    for (f, face) in solid.faces.iter().enumerate() {
        let places = skin.places(f, PLACES);
        let steep = |n: &DVec3| n.dot(pull).clamp(-1.0, 1.0).asin().abs() < wanted - NEAR;
        let count = places.iter().filter(|(_, n)| steep(n)).count();
        // The normal turns evenly over a face. Where it looks up at one place and
        // down at another, a band between them stands along the pull, however
        // thin it is between the places looked at.
        let up = |up: bool| places.iter().any(|(_, n)| (n.dot(pull) > 0.0) == up);
        if count == 0 && !(up(true) && up(false)) {
            continue;
        }
        if count < places.len() {
            out.partly.push(f);
            continue;
        }
        let free = |p: DVec3, n: DVec3, d: DVec3| {
            n.dot(d) > -ALONG && matches!(skin.first_crossing(p + n * off, d), Ok(None))
        };
        let ways = |(p, n): &(DVec3, DVec3)| [free(*p, *n, pull), free(*p, *n, -pull)];
        let ways: Vec<[bool; 2]> = places.iter().map(ways).collect();
        // One place may graze a round.
        let shut = ways.iter().filter(|w| !w[0] && !w[1]).count();
        let open = |k: usize| ways.iter().filter(|w| w[k]).count();
        let turns = matches!(
            face.surface,
            Surface::Plane(_) | Surface::Cylinder(_) | Surface::Cone(_)
        );
        if shut > 1 || shut == ways.len() {
            out.hidden.push(f);
        } else if !turns {
            out.partly.push(f);
        } else if open(0) >= open(1) {
            out.along.push(f);
        } else {
            out.against.push(f);
        }
    }
    // The rounds beside a wall that leans follow it.
    let leans = |g: &FaceId| out.along.contains(g) || out.against.contains(g);
    let beside = |f: FaceId| {
        solid.faces[f].loops.iter().flatten().any(|ce| {
            let e = &solid.edges[ce.edge];
            let p = e.eval(0.5 * (e.t0 + e.t1));
            let mut others = solid.edge_faces(ce.edge).into_iter();
            !e.seam && others.any(|g| g != f && leans(&g) && tangent_at(solid, f, g, p))
        })
    };
    let left: Vec<FaceId> = out.partly.iter().copied().filter(|f| !beside(*f)).collect();
    out.partly = left;
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boolean::subtract;
    use crate::geom::Frame;
    use crate::primitive::{make_box, make_cylinder};

    fn at(x: f64, y: f64, z: f64) -> Frame {
        Frame {
            origin: DVec3::new(x, y, z),
            ..Frame::WORLD
        }
    }

    fn cut(a: &Solid, b: &Solid) -> Solid {
        let made = subtract(a, b).unwrap();
        made.solid().unwrap().clone()
    }

    #[test]
    fn a_box_with_a_wall_has_eight_walls_to_lean() {
        let wanted = 1f64.to_radians();
        let outer = make_box(&at(0.0, 0.0, 0.0), 40.0, 40.0, 20.0).unwrap();
        let four = needed(&outer, DVec3::Z, wanted).unwrap();
        assert_eq!((four.along.len(), four.against.len()), (4, 0));
        let room = make_box(&at(2.0, 2.0, 2.0), 36.0, 36.0, 30.0).unwrap();
        let open = cut(&outer, &room);
        let up = needed(&open, DVec3::Z, wanted).unwrap();
        assert_eq!((up.along.len(), up.against.len()), (8, 0));
        assert!(up.partly.is_empty() && up.hidden.is_empty());
        // Pulled the other way the inner ones leave against the pull.
        let down = needed(&open, -DVec3::Z, wanted).unwrap();
        assert_eq!((down.along.len(), down.against.len()), (4, 4));
    }

    #[test]
    fn a_hole_across_the_pull_is_named_and_a_slot_inside_is_hidden() {
        let wanted = 1f64.to_radians();
        let block = make_box(&at(0.0, 0.0, 0.0), 40.0, 40.0, 20.0).unwrap();
        let across = Frame::new(DVec3::new(20.0, -1.0, 10.0), DVec3::Y, DVec3::X).unwrap();
        let bore = cut(&block, &make_cylinder(&across, 4.0, 42.0).unwrap());
        let found = needed(&bore, DVec3::Z, wanted).unwrap();
        assert_eq!((found.along.len(), found.partly.len()), (4, 1));
        // A slot from the side: its back wall is behind the part both ways.
        let slot = make_box(&at(-1.0, 10.0, 8.0), 11.0, 20.0, 4.0).unwrap();
        let found = needed(&cut(&block, &slot), DVec3::Z, wanted).unwrap();
        assert_eq!((found.along.len(), found.hidden.len()), (4, 3));
    }
}
