// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of healing along part of an edge and of faces with holes: plates of
//! a deck, a cover with a bore, a tube in a hole.

use super::*;
use crate::body::planar_sheet;
use crate::check::check_sheet;
use crate::profile::{circle_points, Loop, LoopKind, Region};
use glam::DVec2;

fn round(center: DVec2, radius: f64) -> Loop {
    let points = circle_points(center, radius);
    Loop {
        segs: Vec::new(),
        points,
        kind: LoopKind::Circle { center, radius },
        src: vec![4],
    }
}

/// A plate `w` x `h` from `origin` along `x` and `y`, with a round hole of
/// radius 2 in its middle when `bored`.
fn plate(origin: DVec3, x: DVec3, y: DVec3, [w, h]: [f64; 2], bored: bool) -> Solid {
    let plane = Plane { origin, x, y };
    let rect = vec![
        DVec2::ZERO,
        DVec2::new(w, 0.0),
        DVec2::new(w, h),
        DVec2::new(0.0, h),
    ];
    let region = Region {
        outer: Loop::polygon(rect, vec![0, 1, 2, 3]),
        holes: if bored {
            vec![round(DVec2::new(0.5 * w, 0.5 * h), 2.0)]
        } else {
            Vec::new()
        },
    };
    planar_sheet(&plane, &[region]).unwrap()
}

fn flat(x: f64, y: f64, size: [f64; 2]) -> Solid {
    plate(DVec3::new(x, y, 0.0), DVec3::X, DVec3::Y, size, false)
}

fn options(distance: f64) -> JoinOptions {
    JoinOptions {
        distance,
        ..JoinOptions::default()
    }
}

/// Every edge of the sheet lies on its faces.
fn exact(s: &Solid) {
    assert_eq!(check_sheet(s), Ok(()));
    for f in 0..s.faces.len() {
        assert!(holds(s, f, &s.faces[f].surface), "face {f}");
    }
}

/// One long plate beside two short ones, a hundredth away: the long edge is
/// cut where the short ones meet.
#[test]
fn a_long_edge_is_healed_to_two_short_ones() {
    let long = flat(0.0, 0.0, [10.0, 10.0]);
    let (low, high) = (flat(10.01, 0.0, [8.0, 4.0]), flat(10.01, 4.0, [8.0, 6.0]));
    let made = heal(&[&long, &low, &high], &options(0.02), &[]).unwrap();
    exact(&made.body);
    assert_eq!(made.body.faces.len(), 3);
    assert_eq!(made.body.free_edges().len(), 7);
    let shared = (0..made.body.edges.len()).filter(|&e| made.body.edge_faces(e).len() == 2);
    assert_eq!(shared.count(), 3);
}

/// A short plate beside the middle of a long one: only the stretch beside it
/// is shared; with the long one frozen, that one keeps its place.
#[test]
fn a_short_plate_joins_the_middle_of_a_long_edge() {
    let long = flat(0.0, 0.0, [10.0, 10.0]);
    let short = flat(10.01, 3.0, [8.0, 4.0]);
    for frozen in [&[][..], &[0][..]] {
        let made = heal(&[&long, &short], &options(0.02), frozen).unwrap();
        exact(&made.body);
        assert_eq!(made.body.free_edges().len(), 8);
        let x: Vec<f64> = (0..made.body.edges.len())
            .filter(|&e| made.body.edge_faces(e).len() == 2)
            .map(|e| made.body.edges[e].eval(made.body.edges[e].t0).x)
            .collect();
        eprintln!("shared edge at {x:?}");
        let want = if frozen.is_empty() { 10.005 } else { 10.0 };
        assert!(x.len() == 1 && (x[0] - want).abs() < 1e-9);
    }
}

/// A corner that only touches the middle of an edge moves nothing there.
#[test]
fn a_corner_beside_an_edge_makes_no_cut() {
    let long = flat(0.0, 0.0, [10.0, 10.0]);
    let turned = plate(
        DVec3::new(10.01, 5.0, 0.0),
        DVec3::new(1.0, 1.0, 0.0).normalize(),
        DVec3::new(-1.0, 1.0, 0.0).normalize() * -1.0,
        [4.0, 4.0],
        false,
    );
    let mut s = Solid::side_by_side(&[&long, &turned]);
    let mut origins: Vec<(usize, EdgeId)> = (0..s.edges.len()).map(|e| (0, e)).collect();
    splits::split(&mut s, &mut origins, 0.02);
    assert_eq!(s.edges.len(), 8);
}

/// A cover with a bore beside a plate that lies higher, then one that is
/// twisted against it: the cover changes and its bore stays on it.
#[test]
fn a_bored_cover_is_healed_with_its_hole() {
    let cover = plate(DVec3::ZERO, DVec3::X, DVec3::Y, [10.0, 10.0], true);
    let higher = plate(
        DVec3::new(10.0, 0.0, 0.01),
        DVec3::X,
        DVec3::Y,
        [10.0, 10.0],
        false,
    );
    let made = heal(&[&cover, &higher], &options(0.02), &[]).unwrap();
    exact(&made.body);
    assert!(matches!(made.body.faces[0].surface, Surface::Plane(_)));
    let up = DVec3::new(0.0, 10.0, 0.01).normalize();
    let twisted = plate(DVec3::X * 10.0, DVec3::X, up, [10.0, 10.0], false);
    let made = heal(&[&cover, &twisted], &options(0.02), &[]).unwrap();
    exact(&made.body);
    assert_eq!(made.body.faces[0].loops.len(), 2);
    assert!(!matches!(made.body.faces[0].surface, Surface::Plane(_)));
}

/// The gaps up to the distance objective are closed but not named.
#[test]
fn the_distance_objective_names_only_wider_gaps() {
    let (a, b) = (flat(0.0, 0.0, [10.0, 10.0]), {
        let at = DVec3::new(10.0, 0.0, 0.01);
        plate(at, DVec3::X, DVec3::Y, [10.0, 10.0], false)
    });
    for (objective, named) in [(0.0, 1), (0.05, 0)] {
        let spec = HealSpec {
            distance: 0.02,
            distance_objective: objective,
            ..HealSpec::default()
        };
        let made = heal_with(&[&a, &b], &spec).unwrap();
        exact(&made.joined.body);
        assert_eq!(made.report.closed.len(), named, "{:?}", made.report);
    }
}
