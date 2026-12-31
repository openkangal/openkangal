// SPDX-License-Identifier: AGPL-3.0-or-later
//! Moved copies come back.

use super::*;
use std::f64::consts::TAU;

const HALF: DVec3 = DVec3::new(30.0, 20.0, 10.0);

/// The nearest place of the box of half sides [`HALF`] about the origin.
fn on_box(points: &[DVec3]) -> Vec<Option<Place>> {
    let near = |p: &DVec3| {
        let clamped = p.clamp(-HALF, HALF);
        let out = *p - clamped;
        if out.length() > 1e-12 {
            let k = (0..3).max_by(|a, b| out[*a].abs().total_cmp(&out[*b].abs()));
            let k = k.unwrap_or(0);
            let mut normal = DVec3::ZERO;
            normal[k] = out[k].signum();
            return Place {
                at: clamped,
                normal,
            };
        }
        let deep = HALF - p.abs();
        let k = (0..3).min_by(|a, b| deep[*a].total_cmp(&deep[*b]));
        let k = k.unwrap_or(0);
        let mut normal = DVec3::ZERO;
        normal[k] = if p[k] < 0.0 { -1.0 } else { 1.0 };
        let mut at = *p;
        at[k] = normal[k] * HALF[k];
        Place { at, normal }
    };
    points.iter().map(|p| Some(near(p))).collect()
}

fn box_mesh() -> (Vec<DVec3>, Vec<[u32; 3]>) {
    let corner = |k: u32| {
        let side = |bit: u32| if k & bit == 0 { -1.0 } else { 1.0 };
        HALF * DVec3::new(side(1), side(2), side(4))
    };
    let quads = [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ];
    let triangles = quads
        .iter()
        .flat_map(|q| [[q[0], q[1], q[2]], [q[0], q[2], q[3]]]);
    ((0..8).map(corner).collect(), triangles.collect())
}

fn moved() -> Pose {
    let axis = DVec3::new(1.0, 2.0, -1.0).normalize();
    Pose::default().then(
        8f64.to_radians() * axis,
        DVec3::ZERO,
        DVec3::new(1.5, -1.0, 2.0),
    )
}

/// `places` as they lie before `pose` brings them where they are.
fn before(places: &[Place], pose: &Pose) -> Vec<Place> {
    let back = pose.turn.transpose();
    let place = |p: &Place| Place {
        at: back * (p.at - pose.shift),
        normal: back * p.normal,
    };
    places.iter().map(place).collect()
}

fn worst(fitted: &Pose, from: &[Place], to: &[Place]) -> f64 {
    let off = from
        .iter()
        .zip(to)
        .map(|(a, b)| fitted.point(a.at).distance(b.at));
    off.fold(0.0, f64::max)
}

const ALL: Options = Options {
    most: 0.0,
    choose: false,
};

#[test]
fn three_pairs_give_the_motion_back() {
    let from = [
        DVec3::ZERO,
        DVec3::new(60.0, 0.0, 0.0),
        DVec3::new(0.0, 40.0, 0.0),
    ];
    let turn = DVec3::new(0.3, -0.5, 0.8);
    let pose = Pose::default().then(turn, DVec3::ZERO, DVec3::new(12.0, -7.0, 30.0));
    let to = from.map(|p| pose.point(p));
    let found = of_pairs(&from, &to).unwrap();
    for (p, q) in from.iter().zip(to) {
        assert!(found.point(*p).distance(q) < 1e-12);
    }
    assert!((found.turn.determinant() - 1.0).abs() < 1e-12);
    let line = [DVec3::ZERO, DVec3::X, 2.0 * DVec3::X];
    assert_eq!(of_pairs(&line, &line), None);
}

#[test]
fn a_moved_copy_of_a_box_comes_back() {
    let (points, triangles) = box_mesh();
    let to = spread_over(&points, &triangles, 3000);
    assert_eq!(to.len(), 3000);
    let from = before(&to, &moved());
    let found = best_fit(&from, &[], &on_box, &ALL, Some(Pose::default()));
    let one = &found[0];
    assert!(worst(&one.pose, &from, &to) < 1e-6, "{one:?}");
    assert!(one.free.is_empty() && one.rounds < 20, "{one:?}");
    assert_eq!(one.share, 1.0);
}

/// Turned far round, no start is given: a box fits in four ways, and they are
/// told.
#[test]
fn without_a_start_all_ways_round_are_found() {
    let (points, triangles) = box_mesh();
    let to = spread_over(&points, &triangles, 3000);
    let pose = Pose::default().then(
        DVec3::new(1.2, 0.4, -2.0),
        DVec3::ZERO,
        DVec3::new(200.0, 50.0, -80.0),
    );
    let from = before(&to, &pose);
    let target: Vec<DVec3> = to.iter().map(|p| p.at).collect();
    let found = best_fit(&from, &target, &on_box, &ALL, None);
    assert_eq!(found.len(), 4);
    assert!(found.iter().all(|f| f.largest < 1e-6));
    let own = found.iter().map(|f| worst(&f.pose, &from, &to));
    assert!(own.fold(f64::INFINITY, f64::min) < 1e-6);
}

/// A sixth of the points belongs to a table under the box.
#[test]
fn foreign_points_are_left_out() {
    let (points, triangles) = box_mesh();
    let on = spread_over(&points, &triangles, 3000);
    let table = [
        DVec3::new(-45.0, -35.0, -18.0),
        DVec3::new(45.0, -35.0, -18.0),
        DVec3::new(45.0, 35.0, -18.0),
        DVec3::new(-45.0, 35.0, -18.0),
    ];
    // It looks down, as the underside of the box does.
    let foreign = spread_over(&table, &[[0, 2, 1], [0, 3, 2]], 600);
    let all: Vec<Place> = on.iter().chain(&foreign).copied().collect();
    let from = before(&all, &moved());
    let start = Some(Pose::default());
    let off = |choose| {
        let options = Options { most: 0.0, choose };
        let found = best_fit(&from, &[], &on_box, &options, start);
        (worst(&found[0].pose, &from[..3000], &on), found[0].share)
    };
    let (with_all, _) = off(false);
    let (chosen, share) = off(true);
    assert!(with_all > 0.5, "{with_all}");
    assert!(chosen < 0.01, "{chosen}");
    assert!((share - 3000.0 / 3600.0).abs() < 0.02, "{share}");
}

#[test]
fn a_tube_turns_and_slides() {
    let on_tube = |points: &[DVec3]| -> Vec<Option<Place>> {
        let near = |p: &DVec3| {
            let normal = DVec3::new(p.x, p.y, 0.0).normalize();
            Place {
                at: 20.0 * normal + p.z * DVec3::Z,
                normal,
            }
        };
        points.iter().map(|p| Some(near(p))).collect()
    };
    let place = |k: usize| {
        let (s, c) = (k as f64 * 0.618 * TAU).sin_cos();
        let normal = DVec3::new(c, s, 0.0);
        Place {
            at: 20.0 * normal + (k as f64 / 10.0 - 50.0) * DVec3::Z,
            normal,
        }
    };
    let to: Vec<Place> = (0..1000).map(place).collect();
    let pose = Pose::default().then(0.05 * DVec3::X, DVec3::ZERO, DVec3::new(1.0, 0.5, 0.0));
    let from = before(&to, &pose);
    let found = best_fit(&from, &[], &on_tube, &ALL, Some(Pose::default()));
    let one = &found[0];
    assert!(one.largest < 1e-6, "{one:?}");
    assert_eq!(one.free.len(), 2);
    assert_eq!(one.free.iter().filter(|f| f.is_turn).count(), 1);
    for f in &one.free {
        assert!(f.along.cross(DVec3::Z).length() < 1e-3, "{f:?}");
    }
}
