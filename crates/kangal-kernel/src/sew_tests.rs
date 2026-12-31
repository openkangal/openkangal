// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sewing sheets and joining curves (G5).

use super::*;
use crate::body::{extrude_sheet, surface_patch};
use crate::curve::{Circle, Curve, Line};
use crate::geom::Plane;
use crate::measure::sheet_properties;
use crate::profile::{find_paths, Curve2};
use crate::revolve::revolve_sheet;
use crate::surface::Surface;
use glam::{DVec2, DVec3};
use std::f64::consts::{FRAC_PI_2, TAU};

fn patch(origin: DVec3, x: DVec3, y: DVec3, size: [f64; 2]) -> Solid {
    surface_patch(
        &Surface::Plane(Plane { origin, x, y }),
        [0.0, size[0]],
        [0.0, size[1]],
    )
    .unwrap()
}

fn flat(x0: f64, y0: f64, size: [f64; 2]) -> Solid {
    patch(DVec3::new(x0, y0, 0.0), DVec3::X, DVec3::Y, size)
}

fn area(s: &Solid) -> f64 {
    sheet_properties(s).unwrap().area
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() <= 1e-6 * (1.0 + b.abs()), "{a} != {b}");
}

#[test]
fn two_sheets_meeting_edge_to_edge_become_one_with_a_shared_edge() {
    let a = flat(0.0, 0.0, [10.0, 10.0]);
    let b = flat(10.0, 0.0, [10.0, 10.0]);
    let j = join(&[&a, &b], &JoinOptions::default()).unwrap();
    assert_eq!(check_sheet(&j.body), Ok(()));
    assert_eq!(j.body.faces.len(), 2);
    assert_eq!(j.body.edges.len(), 7);
    assert_eq!(j.body.vertices.len(), 6);
    assert_eq!(j.body.free_edges().len(), 6);
    assert_eq!(j.body.shells.len(), 1);
    assert!(!j.closed);
    assert_eq!(j.faces, [(0, 0), (1, 0)]);
    close(area(&j.body), 200.0);
}

#[test]
fn a_sheet_facing_the_other_way_is_turned_like_the_first() {
    let a = flat(0.0, 0.0, [10.0, 10.0]);
    // The same square beside it, its normal down.
    let b = patch(DVec3::new(10.0, 0.0, 0.0), DVec3::Y, DVec3::X, [10.0, 10.0]);
    let j = join(&[&a, &b], &JoinOptions::default()).unwrap();
    assert_eq!(j.flipped, [1]);
    assert_eq!(check_sheet(&j.body), Ok(()));
    let up = |f: usize| {
        let face = &j.body.faces[f];
        face.normal(face.surface.project(DVec3::new(15.0, 5.0, 0.0)))
    };
    assert!(up(1).abs_diff_eq(DVec3::Z, 1e-12));
}

#[test]
fn a_gap_just_under_the_merging_distance_joins_and_just_over_it_is_reported() {
    let a = flat(0.0, 0.0, [10.0, 10.0]);
    let near = flat(10.0 + 0.9e-7, 0.0, [10.0, 10.0]);
    let far = flat(10.0 + 1.1e-7, 0.0, [10.0, 10.0]);
    let options = JoinOptions {
        distance: 1e-7,
        ..JoinOptions::default()
    };
    let j = join(&[&a, &near], &options).unwrap();
    assert_eq!(j.body.shells.len(), 1);
    assert_eq!(j.body.edges.len(), 7);
    match join(&[&a, &far], &options) {
        Err(JoinError::Gap { gap }) => assert!((gap - 1.1e-7).abs() < 1e-9, "{gap}"),
        other => panic!("{other:?}"),
    }
    // Without the connexity check the two pieces stay apart in one body.
    let apart = join(
        &[&a, &far],
        &JoinOptions {
            connexity: false,
            ..options
        },
    )
    .unwrap();
    assert_eq!(apart.body.shells.len(), 2);
    assert_eq!(apart.body.edges.len(), 8);
}

#[test]
fn a_gap_within_the_default_distance_but_above_the_kernel_tolerance_needs_healing() {
    let a = flat(0.0, 0.0, [10.0, 10.0]);
    let b = flat(10.0005, 0.0, [10.0, 10.0]);
    match join(&[&a, &b], &JoinOptions::default()) {
        Err(JoinError::Inexact { gap }) => assert!((gap - 5e-4).abs() < 1e-9, "{gap}"),
        other => panic!("{other:?}"),
    }
    // Beyond the merging distance: a gap.
    let c = flat(10.002, 0.0, [10.0, 10.0]);
    match join(&[&a, &c], &JoinOptions::default()) {
        Err(JoinError::Gap { gap }) => assert!((gap - 2e-3).abs() < 1e-9, "{gap}"),
        other => panic!("{other:?}"),
    }
    assert_eq!(
        join(
            &[&a, &b],
            &JoinOptions {
                distance: 0.2,
                ..JoinOptions::default()
            }
        ),
        Err(JoinError::BadDistance)
    );
}

#[test]
fn three_sheets_on_one_edge_are_refused() {
    let a = flat(0.0, 0.0, [10.0, 10.0]);
    let b = flat(10.0, 0.0, [10.0, 10.0]);
    // A wall standing on their shared edge (x = 10).
    let wall = patch(DVec3::new(10.0, 0.0, 0.0), DVec3::Y, DVec3::Z, [10.0, 10.0]);
    match join(&[&a, &b, &wall], &JoinOptions::default()) {
        Err(JoinError::NonManifold { at }) => assert!((at.x - 10.0).abs() < 1e-9),
        other => panic!("{other:?}"),
    }
    // A wall on a joined pair: its edge meets an inner edge.
    let pair = join(&[&a, &b], &JoinOptions::default()).unwrap().body;
    assert!(matches!(
        join(&[&pair, &wall], &JoinOptions::default()),
        Err(JoinError::NonManifold { .. })
    ));
}

#[test]
fn six_squares_close_into_the_skin_of_a_box() {
    let s = 10.0;
    let o = DVec3::ZERO;
    let sides = [
        patch(o, DVec3::X, DVec3::Y, [s, s]),
        patch(DVec3::new(0.0, 0.0, s), DVec3::X, DVec3::Y, [s, s]),
        patch(o, DVec3::X, DVec3::Z, [s, s]),
        patch(DVec3::new(0.0, s, 0.0), DVec3::X, DVec3::Z, [s, s]),
        patch(o, DVec3::Y, DVec3::Z, [s, s]),
        patch(DVec3::new(s, 0.0, 0.0), DVec3::Y, DVec3::Z, [s, s]),
    ];
    let parts: Vec<&Solid> = sides.iter().collect();
    let j = join(&parts, &JoinOptions::default()).unwrap();
    assert!(j.closed);
    assert_eq!(j.body.faces.len(), 6);
    assert_eq!(j.body.edges.len(), 12);
    assert_eq!(j.body.vertices.len(), 8);
    assert!(j.body.free_edges().is_empty());
    assert_eq!(check_sheet(&j.body), Ok(()));
    close(area(&j.body), 600.0);
    // Each face is turned like the first (the bottom, facing +z: inward).
    let mut skin = j.body.clone();
    skin.shells.clear();
    skin.add_lump((0..6).collect());
    skin.invert_faces();
    assert_eq!(check_solid(&skin), Ok(()));
}

#[test]
fn a_revolved_tube_and_an_extruded_one_share_their_circle() {
    // A tube about y from y = 0 to 20 (its seam vertex at x = 10).
    let paths = find_paths(
        &[Curve2::Line {
            a: DVec2::new(10.0, 0.0),
            b: DVec2::new(10.0, 20.0),
        }],
        1e-9,
    )
    .unwrap();
    let (tube, _) = revolve_sheet(&Plane::XY, &paths, DVec2::ZERO, DVec2::Y, TAU).unwrap();
    // A circle of the zx plane (vertex at z = 10) extruded down 10.
    let circle = find_paths(
        &[Curve2::Circle {
            center: DVec2::ZERO,
            radius: 10.0,
        }],
        1e-9,
    )
    .unwrap();
    let (skirt, _) = extrude_sheet(&Plane::ZX, &circle, -DVec3::Y, 0.0, 10.0).unwrap();
    let j = join(&[&tube, &skirt], &JoinOptions::default()).unwrap();
    assert_eq!(check_sheet(&j.body), Ok(()));
    assert_eq!(j.body.shells.len(), 1);
    assert_eq!(j.body.faces.len(), tube.faces.len() + skirt.faces.len());
    close(area(&j.body), TAU * 10.0 * 30.0);
    // The free edges are the two end circles; the shared circle is split
    // at both seam vertices and sewn.
    let free = j.body.free_edges();
    let free_length: f64 = free
        .iter()
        .map(|&e| {
            let e = &j.body.edges[e];
            crate::wireframe::length(&e.curve, e.t0, e.t1)
        })
        .sum();
    close(free_length, 2.0 * TAU * 10.0);
    // The two tubes are tangent where they meet.
    let tangent = JoinOptions {
        tangency: true,
        ..JoinOptions::default()
    };
    assert!(join(&[&tube, &skirt], &tangent).is_ok());
}

#[test]
fn sheets_meeting_at_an_angle_fail_the_tangency_check() {
    let a = flat(0.0, 0.0, [10.0, 10.0]);
    let wall = patch(DVec3::new(10.0, 0.0, 0.0), DVec3::Y, DVec3::Z, [10.0, 10.0]);
    let tangent = JoinOptions {
        tangency: true,
        ..JoinOptions::default()
    };
    match join(&[&a, &wall], &tangent) {
        Err(JoinError::NotTangent { angle, .. }) => close(angle, FRAC_PI_2),
        other => panic!("{other:?}"),
    }
    assert!(join(&[&a, &wall], &JoinOptions::default()).is_ok());
}

fn line(a: DVec3, b: DVec3) -> (Curve, [f64; 2]) {
    (Curve::Line(Line::through(a, b)), [0.0, a.distance(b)])
}

#[test]
fn curves_join_end_to_end_and_corners_fail_the_tangency_check() {
    let v = DVec3::new;
    let a = wire(&[line(v(0.0, 0.0, 0.0), v(10.0, 0.0, 0.0))]).unwrap();
    // A quarter circle leaving tangentially, then a line straight on.
    let arc = Circle {
        center: v(10.0, 5.0, 0.0),
        x: -DVec3::Y,
        y: DVec3::X,
        radius: 5.0,
    };
    let b = wire(&[(Curve::Circle(arc), [0.0, FRAC_PI_2])]).unwrap();
    let c = wire(&[line(v(15.0, 5.0, 0.0), v(15.0, 20.0, 0.0))]).unwrap();
    let tangent = JoinOptions {
        tangency: true,
        ..JoinOptions::default()
    };
    let j = join(&[&a, &b, &c], &tangent).unwrap();
    assert_eq!(check_wire(&j.body), Ok(()));
    assert_eq!(j.body.edges.len(), 3);
    assert_eq!(j.body.vertices.len(), 4);
    assert_eq!(j.edges, [(0, 0), (1, 0), (2, 0)]);
    // A corner.
    let d = wire(&[line(v(10.0, 0.0, 0.0), v(10.0, -10.0, 0.0))]).unwrap();
    match join(&[&a, &d], &tangent) {
        Err(JoinError::NotTangent { angle, at }) => {
            close(angle, FRAC_PI_2);
            assert!(at.abs_diff_eq(v(10.0, 0.0, 0.0), 1e-12));
        }
        other => panic!("{other:?}"),
    }
    assert!(join(&[&a, &d], &JoinOptions::default()).is_ok());
    // Apart, and on top of each other.
    let far = wire(&[line(v(10.5, 0.0, 0.0), v(20.0, 0.0, 0.0))]).unwrap();
    match join(&[&a, &far], &JoinOptions::default()) {
        Err(JoinError::Gap { gap }) => close(gap, 0.5),
        other => panic!("{other:?}"),
    }
    assert!(matches!(
        join(&[&a, &a], &JoinOptions::default()),
        Err(JoinError::Overlap { .. })
    ));
    let sheet = flat(0.0, 0.0, [1.0, 1.0]);
    assert_eq!(
        join(&[&a, &sheet], &JoinOptions::default()),
        Err(JoinError::Mixed)
    );
    assert_eq!(join(&[], &JoinOptions::default()), Err(JoinError::Empty));
}

#[test]
fn a_body_comes_apart_into_domains_or_cells() {
    let a = flat(0.0, 0.0, [10.0, 10.0]);
    let b = flat(10.0, 0.0, [10.0, 10.0]);
    let c = flat(30.0, 0.0, [10.0, 10.0]);
    let apart = JoinOptions {
        connexity: false,
        ..JoinOptions::default()
    };
    let j = join(&[&a, &b, &c], &apart).unwrap().body;
    let domains = disassemble(&j, false).unwrap();
    assert_eq!(domains.len(), 2);
    assert_eq!(domains[0].faces, [0, 1]);
    assert_eq!(domains[1].faces, [2]);
    let cells = disassemble(&j, true).unwrap();
    assert_eq!(cells.len(), 3);
    for cell in &cells {
        assert_eq!(check_sheet(&cell.body), Ok(()));
        close(area(&cell.body), 100.0);
    }
    // A wire: two pieces, three curves.
    let v = DVec3::new;
    let w = wire(&[
        line(v(0.0, 0.0, 0.0), v(10.0, 0.0, 0.0)),
        line(v(10.0, 0.0, 0.0), v(10.0, 10.0, 0.0)),
        line(v(30.0, 0.0, 0.0), v(40.0, 0.0, 0.0)),
    ])
    .unwrap();
    let pieces = disassemble(&w, false).unwrap();
    assert_eq!(pieces.len(), 2);
    assert_eq!(pieces[0].edges, [0, 1]);
    assert_eq!(disassemble(&w, true).unwrap().len(), 3);
}

// ---- merging distance (the hair dryer skin) ----------------------------------

/// A circle of radius `r` in the plane x = `x`, as a one-curve chain.
fn ring(x: f64, r: f64) -> crate::gsd_surface::Chain {
    let c = Curve::Circle(Circle {
        center: DVec3::new(x, 0.0, 0.0),
        x: DVec3::Y,
        y: DVec3::Z,
        radius: r,
    });
    crate::gsd_surface::chain(&[(c, [0.0, TAU])]).unwrap()
}

/// The hair dryer's skin in the kernel: a barrel lofted through three
/// circles, its rear closed by a Fill domed through a point (a fitted
/// surface, whose rim only follows the circle within the fit), its front
/// by a plain Fill. The domed cap and the barrel miss each other by about
/// a millionth of a millimetre: Join sews them within its merging distance
/// into one closed skin, and Close Surface makes the solid.
#[test]
fn a_lofted_barrel_and_a_domed_fill_join_within_the_merging_distance() {
    use crate::gsd_surface::{fill, fill_with, multi_sections, FillOptions, SectionInput};
    let section = |chain| SectionInput {
        chain,
        closing: None,
        reversed: false,
    };
    let barrel = multi_sections(
        &[
            section(ring(0.0, 30.0)),
            section(ring(60.0, 36.0)),
            section(ring(120.0, 34.0)),
        ],
        crate::bspline::Coupling::Ratio,
    )
    .unwrap();
    let dome = fill_with(
        &ring(0.0, 30.0),
        &FillOptions {
            passing: Some(DVec3::new(-12.0, 0.0, 0.0)),
            ..FillOptions::default()
        },
    )
    .unwrap();
    let front = fill(&ring(120.0, 34.0)).unwrap();
    let joined = join(&[&barrel, &dome, &front], &JoinOptions::default()).unwrap();
    assert_eq!(check_sheet(&joined.body), Ok(()));
    assert!(joined.closed, "one closed skin");
    assert_eq!(
        joined.body.faces.len(),
        barrel.faces.len() + dome.faces.len() + front.faces.len()
    );
    let solid = crate::surface_solid::close(&joined.body).unwrap().solid;
    assert_eq!(crate::check::check_solid(&solid), Ok(()));
    let volume = crate::measure::solid_properties(&solid).unwrap().volume;
    // Between the barrel's frustums and with a dome behind it.
    assert!(
        volume > 120.0 * std::f64::consts::PI * 30.0 * 30.0,
        "{volume}"
    );
    assert!(
        volume < 132.0 * std::f64::consts::PI * 36.0 * 36.0,
        "{volume}"
    );
    // A cap drawn on a circle 5e-6 wider than the barrel's rim: the cap,
    // a free-form patch, moves onto the rim (it is the later element).
    let wide = fill_with(
        &ring(0.0, 30.0 + 5e-6),
        &FillOptions {
            passing: Some(DVec3::new(-12.0, 0.0, 0.0)),
            ..FillOptions::default()
        },
    )
    .unwrap();
    let joined = join(&[&barrel, &wide, &front], &JoinOptions::default()).unwrap();
    assert_eq!(check_sheet(&joined.body), Ok(()));
    assert!(joined.closed);
    let solid = crate::surface_solid::close(&joined.body).unwrap().solid;
    assert_eq!(crate::check::check_solid(&solid), Ok(()));
    // Healing does the same.
    let healed =
        crate::heal::heal(&[&barrel, &wide, &front], &JoinOptions::default(), &[]).unwrap();
    assert!(healed.closed);
    // Elements apart by more than the merging distance stay apart.
    let far = fill(&ring(-0.01, 30.0)).unwrap();
    assert!(matches!(
        join(&[&barrel, &far], &JoinOptions::default()),
        Err(JoinError::Gap { .. })
    ));
}
