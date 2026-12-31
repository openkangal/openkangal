// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is left out of a picture while the view moves.

use super::*;

/// A product seen from above, `scale` pixels to the millimetre: every tenth
/// part a plate of 40 mm, the others screws of 1 mm; each has 36 vertices
/// of faces and 24 of edges.
fn product(count: usize) -> (Vec<Piece>, Lengths) {
    let one = [36, 0, 0, 24, 0, 0];
    let pieces = (0..count).map(|i| {
        let half = if i % 10 == 0 { 20.0 } else { 0.5 };
        let at = DVec3::new((i % 50) as f64 * 40.0, (i / 50) as f64 * 40.0, 0.0);
        let half = DVec3::splat(half);
        let from = one.map(|n| i * n);
        Piece::new((at - half, at + half), from, one.map(|n| (i + 1) * n))
    });
    (pieces.collect(), one.map(|n| count * n))
}

fn camera(scale: f64, perspective: bool) -> Camera {
    Camera {
        target: DVec3::ZERO,
        rot: glam::DQuat::IDENTITY,
        scale,
        eye: EYE_DISTANCE,
        perspective,
    }
}

fn count(runs: &[Range<usize>]) -> usize {
    runs.iter().map(|r| r.len()).sum()
}

#[test]
fn of_two_thousand_parts_the_small_ones_are_left_out() {
    let (pieces, lengths) = product(2000);
    // The ball around a screw is 1.73 mm across: one pixel here.
    let runs = without_small(&pieces, lengths, &camera(0.6, false), 1.0).unwrap();
    assert_eq!(count(&runs.faces), 200 * 36);
    assert_eq!(count(&runs.edges), 200 * 24);
    assert_eq!(runs.faces[1], 360..396);
    assert!(runs.sheets.is_empty() && runs.points.is_empty());
    // Two pixels and more: everything is drawn. A screen with twice the
    // pixels shows it at half the scale.
    assert!(without_small(&pieces, lengths, &camera(1.2, false), 1.0).is_none());
    assert!(without_small(&pieces, lengths, &camera(0.6, false), 2.0).is_none());
}

#[test]
fn what_stands_behind_the_bodies_stays() {
    let (pieces, mut lengths) = product(2);
    lengths[1] = 9;
    lengths[3] += 8;
    let runs = without_small(&pieces, lengths, &camera(0.6, false), 1.0).unwrap();
    assert_eq!(runs.faces, [0..36]);
    assert_eq!(runs.sheets, [0..9]);
    assert_eq!(runs.edges, [0..24, 48..56]);
}

#[test]
fn a_rod_stays_and_a_near_part_of_a_perspective_view_too() {
    let of = |half: DVec3, z: f64| {
        let at = DVec3::new(0.0, 0.0, z);
        vec![Piece::new((at - half, at + half), [0; 6], [36; 6])]
    };
    let cam = camera(0.5, false);
    // A rod of 0.1 mm and 100 mm long, seen along its length as well.
    let rod = of(DVec3::new(0.05, 0.05, 50.0), 0.0);
    assert!(without_small(&rod, [36; 6], &cam, 1.0).is_none());
    // Halfway to the eye all is twice as large.
    let cam = camera(0.7, true);
    let half = DVec3::splat(0.5);
    assert!(without_small(&of(half, 0.0), [36; 6], &cam, 1.0).is_some());
    let near = 0.5 * cam.eye_distance();
    assert!(without_small(&of(half, near), [36; 6], &cam, 1.0).is_none());
}

#[test]
fn a_ball_is_as_large_as_the_angle_of_the_view_says() {
    // A view 1080 pixels high that takes in 45 degrees: a ball of 1 mm at
    // 1000 mm from the eye has 540 / tan(22.5 degrees) / 1000 = 1.30 pixels.
    let eye = 540.0 / 22.5f64.to_radians().tan();
    let cam = Camera {
        eye,
        ..camera(eye / 1000.0, true)
    };
    let ball = Piece {
        centre: DVec3::ZERO,
        radius: 0.5,
        from: [0; 6],
        to: [36; 6],
    };
    let seen = ball.seen(&cam, 1.0);
    assert!((seen - 1.3037).abs() < 1e-3, "{seen}");
}
