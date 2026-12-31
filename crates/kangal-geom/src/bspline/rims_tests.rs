// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rims on faces and half the way, against tubes and flat sheets.

use super::*;
use crate::geom::Frame;
use crate::surface::Cylinder;

/// A flat sheet of 4 by 4 points between the corners `o`, `o + x`, `o + y`.
fn flat(o: DVec3, x: DVec3, y: DVec3) -> BsplineSurface {
    let knots = vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0];
    let points = (0..16)
        .map(|k| o + x * ((k / 4) as f64 / 3.0) + y * ((k % 4) as f64 / 3.0))
        .collect();
    BsplineSurface::new([3, 3], [knots.clone(), knots], [4, 4], points, None).unwrap()
}

fn tube() -> Surface {
    Surface::Cylinder(Cylinder {
        frame: Frame::WORLD,
        radius: 25.0,
    })
}

#[test]
fn a_curve_on_a_tube_gives_the_bend_across_it() {
    let tube = tube();
    // Across goes 35 degrees off the round way, so the curve 35 off the axis.
    let lean = 35f64.to_radians().tan();
    let curve = |t: f64| {
        let z = 20.0 * t;
        let a = -z * lean / 25.0;
        DVec3::new(25.0 * a.cos(), 25.0 * a.sin(), z)
    };
    let rim = FaceRim::new(&tube, &curve, DVec3::Y).unwrap();
    let [p, m, bend] = rim.at(0.5).unwrap();
    assert!(p.distance(curve(0.5)) < 1e-9);
    assert!((m.length() - 1.0).abs() < 1e-9 && m.y > 0.0);
    assert!((bend.length() - 0.026840).abs() < 1e-6, "{}", bend.length());
}

/// A sheet beside a tube is led onto a line in the middle of it.
#[test]
fn a_side_meets_the_middle_of_a_face() {
    let tube = tube();
    let o = DVec3::new(26.0, 1.0, 0.0);
    let sheet = flat(o, DVec3::Y * 20.0, DVec3::Z * 30.0);
    let curve = |t: f64| o + DVec3::Z * (30.0 * t);
    let rim = FaceRim::new(&tube, &curve, DVec3::Y).unwrap();
    let at = |t: f64| rim.at(t);
    let goal = SideGoal {
        side: Side::UMin,
        order: 2,
        tension: 1.0,
        rim: &at,
        breaks: Vec::new(),
        degree: 1,
    };
    let made = match_sides(&sheet, &[goal], Give::default()).unwrap();
    let c = &made.left[0];
    assert!(c.gap.value < 1e-6 && c.angle.value < 1e-5, "{c:?}");
    assert!(c.curvature.value < 1e-3, "{c:?}");
    let p = made.surface.eval(DVec2::new(0.0, 0.5));
    assert!((p.truncate().length() - 25.0).abs() < 1e-6);
}

/// Two flat sheets that lean 5 and 3 degrees: the common plane is 4 degrees
/// from both, and it is the same whichever is named first.
#[test]
fn both_go_half_the_way() {
    let lean = |deg: f64| {
        let (s, c) = deg.to_radians().sin_cos();
        DVec3::new(c, 0.0, s)
    };
    let left = flat(DVec3::ZERO, -lean(5.0) * 30.0, DVec3::Y * 40.0);
    let right = flat(DVec3::Z * 0.2, lean(-3.0) * 30.0, DVec3::Y * 40.0);
    let give = Give::default();
    let (a, b) = ((&left, Side::UMin), (&right, Side::UMin));
    let [l, r] = half_way(a, b, 1, give).unwrap();
    let [r2, l2] = half_way(b, a, 1, give).unwrap();
    for k in 0..=8 {
        let uv = DVec2::new(0.0, k as f64 / 8.0);
        let (p, q) = (l.surface.eval(uv), r.surface.eval(uv));
        assert!((p.z - 0.1).abs() < 1e-3 && p.distance(q) < 1e-2, "{p} {q}");
        let (n, m) = (l.surface.normal(uv), r.surface.normal(uv));
        assert!(n.dot(m).abs() > 1.0 - 1e-8);
        for (old, new) in [(&left, n), (&right, m)] {
            let turn = old.normal(uv).dot(new).abs().min(1.0).acos().to_degrees();
            assert!((turn - 4.0).abs() < 1e-2, "{turn}");
        }
        assert!(p.distance(l2.surface.eval(uv)) < 1e-9);
        assert!(q.distance(r2.surface.eval(uv)) < 1e-9);
    }
    // A sheet folded back is no neighbour to go half the way with.
    let folded = flat(DVec3::ZERO, -lean(4.0) * 30.0, DVec3::Y * 40.0);
    assert!(half_way(a, (&folded, Side::UMin), 1, give).is_err());
}
