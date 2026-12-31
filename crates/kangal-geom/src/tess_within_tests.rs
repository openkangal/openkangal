// SPDX-License-Identifier: AGPL-3.0-or-later
//! The mesh within a distance: how far it stands off, that it is closed,
//! and that its triangles go where they are needed.

use super::*;
use crate::primitive::{make_box, make_cone, make_cylinder, make_sphere, make_torus};
use crate::testing::{assert_watertight, cut_cylinder, sphere_cut, spline_sphere};

const MOST: usize = 1 << 20;

/// How far the middles of edges and triangles stand off the surfaces.
fn off_surface(solid: &Solid, mesh: &Mesh) -> f64 {
    let off = |face: u32, p: DVec3| {
        let s = &solid.faces[face as usize].surface;
        s.eval(s.project(p)).distance(p)
    };
    mesh.tris
        .iter()
        .flat_map(|t| {
            let [a, b, c] = t.p;
            [
                (a + b) / 2.0,
                (b + c) / 2.0,
                (c + a) / 2.0,
                (a + b + c) / 3.0,
            ]
            .map(|p| off(t.face, p))
        })
        .fold(0.0, f64::max)
}

#[test]
fn the_segments_of_a_circle_keep_the_distance_asked_for() {
    for radius in [0.01, 1.0, 250.0, 1e4] {
        for part in [1e-5, 1e-3, 0.02] {
            let sag = radius * part;
            let n = segments_within(radius, sag);
            assert!(sagitta(radius, n) <= sag * (1.0 + 1e-3), "{radius} {part}");
        }
    }
    // Nothing to see: the fewest there are, never less than a round shape.
    assert_eq!(segments_within(0.01, 1.0), LADDER[0]);
    assert_eq!(segments_within(0.0, 0.1), LADDER[0]);
    // Equal radii that differ in the last digit come out equal.
    let sag = sagitta(5.0, 96);
    let near = f64::from_bits(5.0_f64.to_bits() + 1);
    assert_eq!(segments_within(5.0, sag), segments_within(near, sag));
}

#[test]
fn every_kind_of_face_stays_within_the_distance_and_closed() {
    let f = Frame::WORLD;
    let bodies = [
        ("cylinder", make_cylinder(&f, 10.0, 4.0).unwrap()),
        ("cone", make_cone(&f, 10.0, 2.0, 7.0).unwrap()),
        ("sphere", make_sphere(&f, 6.0).unwrap()),
        ("torus", make_torus(&f, 20.0, 3.0).unwrap()),
        ("cut cylinder", cut_cylinder(2.0, 5.0, 0.8).0),
        ("cap", sphere_cut(4.0, 1.0, 0.3, true).0),
    ];
    for (name, solid) in bodies {
        for sag in [0.1, 0.01, 0.002] {
            let mesh = tessellate_within(&solid, sag, MOST).mesh;
            assert_watertight(&mesh);
            let off = off_surface(&solid, &mesh);
            assert!(off <= 2.6 * sag, "{name} at {sag}: {off}");
        }
    }
}

#[test]
fn a_free_form_face_is_followed_as_closely() {
    let solid = spline_sphere(4.0);
    for sag in [0.02, 0.005] {
        let mesh = tessellate_within(&solid, sag, MOST).mesh;
        assert_watertight(&mesh);
        let off = off_surface(&solid, &mesh);
        assert!(off <= 3.0 * sag, "{sag}: {off}");
    }
}

/// What the test above measures with: the closest point at a pole of a
/// free-form face, where a row of its parameters is one point.
#[test]
fn the_closest_point_is_found_beside_a_pole() {
    let solid = spline_sphere(4.0);
    let surface = &solid.faces[0].surface;
    for lean in [0.003, 0.03, 0.1, 0.15, 0.3] {
        for k in 0..24_i32 {
            let (round, up) = (
                (f64::from(k) + 0.3) * PI / 12.0,
                if k % 2 == 0 { 1.0 } else { -1.0 },
            );
            let flat = DVec3::new(f64::cos(round), f64::sin(round), 0.0);
            let dir = flat * f64::sin(lean) + DVec3::Z * (up * f64::cos(lean));
            for radius in [3.98, 3.9999, 4.0, 4.03] {
                let p = dir * radius;
                let foot = surface.eval(surface.project(p));
                let off = foot.distance(dir * 4.0);
                assert!(off < 1e-5, "{lean} {round} {radius}: {off}");
            }
        }
    }
}

/// The reason for steps of its own in every direction: a large ring of a
/// thin wire.
#[test]
fn a_large_thin_ring_has_its_steps_round_it_only() {
    let ring = make_torus(&Frame::WORLD, 1000.0, 1.0).unwrap();
    let sag = 0.05;
    let mesh = tessellate_within(&ring, sag, MOST).mesh;
    let even = 2 * segments_within(1001.0, sag).pow(2);
    assert!(mesh.tris.len() * 8 < even, "{}", mesh.tris.len());
    assert!(off_surface(&ring, &mesh) <= 2.6 * sag);
}

#[test]
fn no_more_triangles_than_allowed() {
    let ball = make_sphere(&Frame::WORLD, 100.0).unwrap();
    let mesh = tessellate_within(&ball, 1e-3, 20_000).mesh;
    assert!(mesh.tris.len() <= 20_000, "{}", mesh.tris.len());
    assert_watertight(&mesh);
}

#[test]
fn a_body_of_planes_needs_nothing_finer() {
    let f = Frame::WORLD;
    assert_eq!(own_error(&make_box(&f, 10.0, 20.0, 30.0).unwrap()), 0.0);
    let round = own_error(&make_cylinder(&f, 10.0, 4.0).unwrap());
    assert!((round - sagitta(10.0, CIRCLE_SEGMENTS)).abs() < 1e-12);
}
