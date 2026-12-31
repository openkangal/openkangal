// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;

/// 11 points a side over a cube of 10 mm; everything within 4.5 of the axis z
/// is fluid that turns about it, faster outside.
fn turning() -> RoomGrid {
    let mut g = RoomGrid {
        origin: [-5.0; 3],
        step: 1.0,
        count: [11; 3],
        ..RoomGrid::default()
    };
    for i in 0..g.len() as u32 {
        let [x, y, z] = g.place([i % 11, i / 11 % 11, i / 121]);
        g.depth.push((4.5 - x.hypot(y)) as f32);
        g.velocity.push([-y as f32, x as f32, 0.0]);
        g.pressure.push(z as f32);
    }
    g
}

#[test]
fn values_run_straight_between_the_points() {
    let g = turning();
    assert!(g.is_sound() && !g.is_empty());
    assert_eq!(g.bounds(), ([-5.0; 3], [5.0; 3]));
    let v = g.at([1.25, -2.5, 3.75]).unwrap();
    for (own, wanted) in v.velocity.iter().zip([2.5, 1.25, 0.0]) {
        assert!((own - wanted).abs() < 1e-6);
    }
    assert!((v.pressure - 3.75).abs() < 1e-6);
    assert!(g.at([5.0; 3]).is_some(), "the last point belongs to it");
    assert!(g.at([5.1, 0.0, 0.0]).is_none());
    assert!((g.fastest() - 4.472_136).abs() < 1e-5, "{}", g.fastest());
}

#[test]
fn a_line_goes_round_the_axis() {
    let g = turning();
    let line = g.line([3.0, 0.0, 0.5]);
    assert_eq!(line.points.len(), line.speed.len());
    assert!(line.points.len() > 100);
    for p in &line.points[..100] {
        assert!((p[0].hypot(p[1]) - 3.0).abs() < 0.3, "{p:?}");
        assert!((p[2] - 0.5).abs() < 1e-9);
    }
    // Nothing starts in the material.
    assert!(g.line([4.9, 0.0, 0.0]).points.is_empty());
}

/// Up to the wall the fluid keeps its speed, and a point right on it, at rest because it was
/// taken for material, is no hole in the flow.
#[test]
fn a_wall_does_not_slow_the_picture_down() {
    let mut g = RoomGrid {
        origin: [0.0; 3],
        step: 1.0,
        count: [5, 3, 3],
        ..RoomGrid::default()
    };
    for i in 0..g.len() as u32 {
        // The fluid ends at x = 3 on one side and at x = 0.5 on the other.
        let x = f64::from(i % 5);
        let depth = (3.0 - x).min(x - 0.5);
        g.depth.push(if depth == 0.0 { -0.0 } else { depth as f32 });
        let v = if depth > 0.0 { 2.0 } else { 0.0 };
        g.velocity.push([v, 0.0, 0.0]);
        g.pressure.push(if depth > 0.0 { 7.0 } else { 0.0 });
    }
    for x in [0.55, 1.0, 1.7, 2.4, 2.999] {
        let v = g.at([x, 1.2, 0.8]).unwrap();
        assert!(v.depth > 0.0, "{x}");
        assert!((v.speed() - 2.0).abs() < 1e-9, "{x}: {}", v.speed());
        assert!((v.pressure - 7.0).abs() < 1e-9, "{x}");
    }
    for x in [0.3, 3.0, 3.5] {
        assert!(g.at([x, 1.2, 0.8]).unwrap().depth <= 0.0, "{x}");
    }
}
