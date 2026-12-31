// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;
use kangal_field::vec3::dot;
use std::f64::consts::PI;

#[test]
fn a_ball_is_closed_and_faces_outwards() {
    let b = ball([1.0, 2.0, 3.0], 2.0, 3);
    assert_eq!((b.points.len(), b.triangles.len()), (642, 1280));
    let mut sum = [0.0; 3];
    let mut area = 0.0;
    for p in b.pieces() {
        assert!(dot(p.normal, sub(p.centre, [1.0, 2.0, 3.0])) > 0.0);
        add(&mut sum, p.area, p.normal);
        area += p.area;
    }
    assert!(norm(sum) < 1e-12);
    assert!((area / (16.0 * PI) - 1.0).abs() < 0.01);
}

#[test]
fn a_disc_has_its_area_and_faces_up() {
    let d = disc(0.5, 7);
    assert_eq!(d.triangles.len(), 6 * 49);
    let area: f64 = d.pieces().map(|p| p.area).sum();
    assert!((area / (0.25 * PI) - 1.0).abs() < 1e-12);
    assert!(d.pieces().all(|p| p.normal[2] > 0.999));
}

#[test]
fn a_ring_begins_at_its_start() {
    let r = ring([0.0, 0.0, 2.0], [3.0, 0.0, 1.0], 4).unwrap();
    assert!((r[0][0] - 1.0).abs() < 1e-12 && (r[1][1] - 1.0).abs() < 1e-12);
    assert!(r.iter().all(|d| d[2].abs() < 1e-12));
    assert!(ring([0.0, 0.0, 1.0], [0.0, 0.0, 1.0], 4).is_none());
}
