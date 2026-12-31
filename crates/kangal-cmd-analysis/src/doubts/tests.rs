// SPDX-License-Identifier: AGPL-3.0-or-later
//! The area of sections against the areas of plain shapes; the rules
//! themselves are tested on whole documents (session_told_before_tests.rs).

use super::by_hand::section_area;
use super::Weight;
use glam::DVec3;
use kangal_kernel::geom::Frame;
use kangal_kernel::primitive::{make_box, make_cylinder};
use kangal_kernel::tess::tessellate;

#[test]
fn sections_of_a_box_and_a_bar() {
    let block = tessellate(&make_box(&Frame::WORLD, 120.0, 20.0, 10.0).unwrap());
    let triangles = || block.tris.iter().map(|t| t.p);
    let cut = |n: DVec3, at: f64| section_area(triangles(), n, at);
    let (lo, hi) = block.bounds().unwrap();
    let middle = 0.5 * (lo + hi);
    assert!((cut(DVec3::X, middle.x) - 200.0).abs() < 1e-9);
    assert!((cut(-DVec3::X, -middle.x) - 200.0).abs() < 1e-9);
    assert!((cut(DVec3::Y, middle.y) - 1200.0).abs() < 1e-9);
    // Slanted: the section is longer by one over the cosine.
    let n = DVec3::new(1.0, 0.0, 0.1).normalize();
    let want = 200.0 / n.x;
    assert!((cut(n, n.dot(middle)) - want).abs() < 1e-9);
    assert_eq!(cut(DVec3::X, hi.x + 1.0), 0.0);
    let round = tessellate(&make_cylinder(&Frame::WORLD, 10.0, 50.0).unwrap());
    let area = section_area(round.tris.iter().map(|t| t.p), DVec3::Z, 25.0);
    let whole = std::f64::consts::PI * 100.0;
    assert!(area < whole && area > 0.98 * whole, "{area}");
}

#[test]
fn what_stops_comes_first() {
    let mut all = [Weight::Look, Weight::Stops, Weight::LikelyWrong];
    all.sort();
    assert_eq!(all, [Weight::Stops, Weight::LikelyWrong, Weight::Look]);
}
