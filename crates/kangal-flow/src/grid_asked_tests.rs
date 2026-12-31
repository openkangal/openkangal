// SPDX-License-Identifier: AGPL-3.0-or-later
use super::build;
use crate::walls::{Ball, NoWalls};
use crate::{Fineness, Finer, Mesh, Place, Room, Space};
use glam::DVec3;

fn room() -> Room {
    Room::Box {
        low: DVec3::splat(-1.0),
        high: DVec3::splat(1.0),
        openings: Vec::new(),
        repeats: [false; 3],
    }
}

/// The largest cell whose centre lies in `within`, as the side of a cube.
fn largest(m: &Mesh, within: impl Fn(DVec3) -> bool) -> f64 {
    let own = m.centre.iter().zip(&m.volume).filter(|c| within(*c.0));
    own.map(|c| c.1.cbrt()).fold(0.0, f64::max)
}

/// Cells in a region are as small as is asked for, and far from it as large as ever.
#[test]
fn a_region_has_the_size_asked_for() {
    let place = Space::Ball {
        middle: DVec3::splat(-0.6),
        radius: 0.2,
    };
    let fine = Fineness {
        within: vec![Finer { place, size: 0.07 }],
        ..Fineness::even(0.25)
    };
    let m = build(&NoWalls, &room(), &fine, &|| false).unwrap().mesh;
    assert!(m.is_sound());
    let near = |p: DVec3| p.distance(DVec3::splat(-0.6)) < 0.2;
    let small = largest(&m, near);
    assert!((small - 0.0625).abs() < 1e-9, "{small}");
    let far = largest(&m, |p| p.min_element() > 0.5);
    assert!((far - 0.25).abs() < 1e-9, "{far}");
}

/// The cells at a face are as small as is asked for, whichever cells its other faces have.
#[test]
fn a_face_has_the_size_asked_for() {
    let ball = Ball {
        centre: DVec3::new(0.03, -0.05, 0.02),
        radius: 0.4,
        face: 4,
    };
    let at = |face: u32| {
        let fine = Fineness {
            on_faces: [(face, 0.07)].into(),
            ..Fineness::even(0.25)
        };
        let m = build(&ball, &room(), &fine, &|| false).unwrap().mesh;
        assert!(m.is_sound());
        let walls = m.bounds.iter().filter(|b| b.place == Place::Wall(4));
        let size = walls.map(|b| m.volume[b.cell as usize].cbrt());
        size.fold(0.0, f64::max)
    };
    let (own, other) = (at(4), at(5));
    assert!(own < 0.09, "{own}");
    assert!(other > 0.2, "{other}");
}
