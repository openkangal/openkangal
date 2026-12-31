// SPDX-License-Identifier: AGPL-3.0-or-later
//! Turning up to a surface: a square ring segment stopped by a plane, a
//! cylinder and the next face of a body, against integrals of the angle at
//! which each radius is stopped.

use super::*;
use crate::geom::Frame;
use crate::measure::solid_properties;
use crate::primitive::{make_box, make_cylinder};
use crate::prism::FaceTag;
use crate::profile::{find_loops, regions, Curve2, Region};
use crate::revolve::revolve;
use crate::surface::{Cylinder, Sphere};
use glam::DVec2;
use std::f64::consts::{FRAC_PI_2, PI};

const INNER: f64 = 10.0;
const OUTER: f64 = 14.0;
const HEIGHT: f64 = 3.0;

/// The profile stands on the x axis, z is the turning axis.
fn plane() -> Plane {
    Plane {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Z,
    }
}

fn corners() -> [DVec2; 4] {
    [
        DVec2::new(INNER, 0.0),
        DVec2::new(OUTER, 0.0),
        DVec2::new(OUTER, HEIGHT),
        DVec2::new(INNER, HEIGHT),
    ]
}

fn profile() -> Vec<Region> {
    let c = corners();
    let lines: Vec<Curve2> = (0..4)
        .map(|i| Curve2::Line {
            a: c[i],
            b: c[(i + 1) % 4],
        })
        .collect();
    regions(&find_loops(&lines, 1e-9))
}

/// Points along the boundary of the profile.
fn outline() -> Vec<DVec3> {
    let c = corners();
    let side = |i: usize| (0..8).map(move |k| c[i].lerp(c[(i + 1) % 4], k as f64 / 8.0));
    (0..4)
        .flat_map(side)
        .map(|p| plane().point(p, 0.0))
        .collect()
}

fn turn() -> Turn {
    Turn {
        origin: DVec3::ZERO,
        dir: DVec3::Z,
        sense: 1.0,
        most: TAU - 0.01,
    }
}

/// The profile turned by `angle`, with its start and far faces.
fn turned(angle: f64) -> (Solid, Vec<FaceId>, Vec<FaceId>) {
    let (solid, tags) = revolve(&plane(), &profile(), DVec2::ZERO, DVec2::Y, angle).unwrap();
    let faces = |start: bool| {
        let wanted = |t: &FaceTag| match t {
            FaceTag::StartCap { .. } => start,
            FaceTag::EndCap { .. } => !start,
            FaceTag::Side { .. } => false,
        };
        (0..tags.len()).filter(|&f| wanted(&tags[f])).collect()
    };
    (solid, faces(true), faces(false))
}

fn volume(solid: &Solid) -> f64 {
    solid_properties(solid).unwrap().volume
}

/// The volume when radius `r` is stopped at `stop(r)`.
fn expected(stop: impl Fn(f64) -> f64) -> f64 {
    let n = 2000;
    let h = (OUTER - INNER) / n as f64;
    let sum: f64 = (0..=n)
        .map(|k| {
            let r = INNER + h * k as f64;
            let weight = match k {
                0 => 1.0,
                k if k == n => 1.0,
                k if k % 2 == 1 => 4.0,
                _ => 2.0,
            };
            weight * r * stop(r)
        })
        .sum();
    HEIGHT * sum * h / 3.0
}

fn assert_trimmed(surface: &Surface, stop: impl Fn(f64) -> f64) -> f64 {
    let TurnStop::Trim(limit) = turn_stop(surface, &turn(), &outline()).unwrap() else {
        panic!("not one angle for all");
    };
    let (tool, start, far) = turned(limit.far());
    let ends = Ends {
        start: &start,
        far: &far,
    };
    let trimmed = limit.trim(&tool, ends).unwrap();
    let (is, want) = (volume(&trimmed.solid), expected(stop));
    assert!((is - want).abs() < 1e-6 * want, "{is} for {want}");
    let limits = trimmed.faces.iter().filter(|f| **f == TrimFace::Limit);
    assert_eq!(limits.count(), 1);
    is
}

/// A post that stands in the way at 90 degrees.
fn post() -> Cylinder {
    let frame = Frame::new(DVec3::new(0.0, 12.0, -5.0), DVec3::Z, DVec3::X).unwrap();
    Cylinder { frame, radius: 3.0 }
}

fn at_post(r: f64) -> f64 {
    ((r * r + 144.0 - 9.0) / (24.0 * r)).asin()
}

#[test]
fn a_plane_through_the_axis_is_one_angle() {
    let (s, c) = (2.0f64).sin_cos();
    let plane = Plane {
        origin: DVec3::new(0.0, 0.0, 7.0),
        x: DVec3::new(c, s, 0.0),
        y: DVec3::Z,
    };
    let stop = turn_stop(&Surface::Plane(plane), &turn(), &outline()).unwrap();
    let TurnStop::At(angle) = stop else {
        panic!("{stop:?}");
    };
    // The plane goes on beyond the axis: it is met on either side of it.
    assert!((angle - 2.0).abs() < 1e-9, "{angle}");
    let other = Turn {
        sense: -1.0,
        ..turn()
    };
    let stop = turn_stop(&Surface::Plane(plane), &other, &outline()).unwrap();
    assert!(matches!(stop, TurnStop::At(a) if (a - (PI - 2.0)).abs() < 1e-9));
}

#[test]
fn a_plane_beside_the_axis_stops_each_radius_at_its_angle() {
    for flipped in [false, true] {
        let (x, y) = if flipped {
            (DVec3::Z, DVec3::Y)
        } else {
            (DVec3::Y, DVec3::Z)
        };
        let plane = Plane {
            origin: DVec3::new(5.0, 0.0, 0.0),
            x,
            y,
        };
        assert_trimmed(&Surface::Plane(plane), |r| (5.0 / r).acos());
    }
}

#[test]
fn a_post_stops_the_ring_as_a_surface_and_as_the_next_face() {
    let by_surface = assert_trimmed(&Surface::Cylinder(post()), at_post);
    let body = make_cylinder(&post().frame, post().radius, 20.0).unwrap();
    let (tool, start, far) = turned(turn().most);
    let ends = Ends {
        start: &start,
        far: &far,
    };
    let next = up_to_next(&tool, ends, &body, &turn(), true).unwrap();
    let is = volume(&next.solid);
    assert!((is - by_surface).abs() < 1e-6 * is, "{is} {by_surface}");
}

#[test]
fn what_does_not_stop_the_whole_ring_is_refused() {
    // Too small a ball.
    let frame = Frame::new(DVec3::new(0.0, 12.0, 1.5), DVec3::Z, DVec3::X).unwrap();
    let ball = Surface::Sphere(Sphere { frame, radius: 1.0 });
    let said = turn_stop(&ball, &turn(), &outline());
    assert_eq!(said, Err(UpToError::NotCovered));
    // A post on which the ring starts.
    let mut on = post();
    on.frame.origin = DVec3::new(12.0, 0.0, -5.0);
    on.radius = 1.0;
    let said = turn_stop(&Surface::Cylinder(on), &turn(), &outline());
    assert_eq!(said, Err(UpToError::Crosses));
    // A block that stops only the outer half: the inner half goes round.
    let half = Frame::new(DVec3::new(-1.0, 12.0, -5.0), DVec3::Z, DVec3::X).unwrap();
    let block = make_box(&half, 2.0, 10.0, 20.0).unwrap();
    let (tool, start, far) = turned(FRAC_PI_2 * 2.0);
    let ends = Ends {
        start: &start,
        far: &far,
    };
    let said = up_to_next(&tool, ends, &block, &turn(), true);
    assert!(
        matches!(said, Err(UpToError::Again | UpToError::NotCovered)),
        "{said:?}"
    );
}
