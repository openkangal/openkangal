// SPDX-License-Identifier: AGPL-3.0-or-later
//! Meshes for drawing: round where they are round, and closed.

use super::*;
use crate::geom::{Frame, Mesh};
use crate::primitive::{make_cylinder, make_torus};
use crate::testing::{assert_watertight, cut_cylinder, spline_sphere};

/// How far the middles of the pieces of the edges stand off a circle of
/// `radius` about the z axis.
fn off_circle(mesh: &Mesh, radius: f64) -> f64 {
    (mesh.edges.iter())
        .map(|[a, b]| (*a + *b) / 2.0)
        .filter(|m| m.truncate().length() > 0.9 * radius)
        .map(|m| radius - m.truncate().length())
        .fold(0.0, f64::max)
}

/// The rim of a wheel, in a body that may have hardly any triangles.
#[test]
fn a_ring_stays_round_however_few_triangles_it_may_have() {
    let wheel = make_cylinder(&Frame::WORLD, 200.0, 20.0).unwrap();
    for asked in [0.3, 0.03, 0.003] {
        for most in [1 << 20, 1_000, 10] {
            let mesh = tessellate_drawn(&wheel, asked, most).mesh;
            assert_watertight(&mesh);
            let off = off_circle(&mesh, 200.0);
            assert!(
                off <= 1.01 * LOOSEST_ROUND * asked,
                "{off} at {asked}, {most}"
            );
        }
        let free = tessellate_drawn(&wheel, asked, 1 << 20);
        assert!(off_circle(&free.mesh, 200.0) <= 1.01 * asked);
        assert_eq!(free.sag, asked);
    }
}

#[test]
fn a_mesh_of_few_triangles_is_closed_and_no_farther_off_than_it_says() {
    let bodies = [
        ("free-form ball", spline_sphere(40.0)),
        ("cut cylinder", cut_cylinder(20.0, 50.0, 0.8).0),
        ("torus", make_torus(&Frame::WORLD, 200.0, 3.0).unwrap()),
    ];
    for (name, solid) in bodies {
        let size = size(&solid);
        for most in [1 << 20, 2_000, 10] {
            let made = tessellate_drawn(&solid, 0.002, most);
            assert_watertight(&made.mesh);
            assert!(made.sag <= LOOSEST * size + 0.006, "{name}: {}", made.sag);
            let off = |p: DVec3, face: u32| {
                let s = &solid.faces[face as usize].surface;
                s.eval(s.project(p)).distance(p)
            };
            let far = (made.mesh.tris.iter())
                .map(|t| off((t.p[0] + t.p[1] + t.p[2]) / 3.0, t.face))
                .fold(0.0, f64::max);
            assert!(far <= 3.0 * made.sag, "{name}, {most}: {far}");
        }
    }
}

/// More triangles than one face may have: it is made less fine, and says so,
/// instead of having a part of it left as it was at the start.
#[test]
fn a_face_with_too_many_triangles_is_less_fine_everywhere() {
    let solid = spline_sphere(40.0);
    let made = tessellate_drawn(&solid, 0.001, 1 << 20);
    assert_watertight(&made.mesh);
    assert!(made.sag > 0.001 && made.sag <= 0.01, "{}", made.sag);
    let far = (made.mesh.tris.iter())
        .map(|t| 40.0 - ((t.p[0] + t.p[1] + t.p[2]) / 3.0).length())
        .fold(0.0, f64::max);
    assert!(far <= 3.0 * made.sag, "{far} at {}", made.sag);
}

/// An edge fitted with a knot at every degree of an arc.
#[test]
fn samples_that_change_nothing_are_left_out() {
    let arc = |radius: f64| -> Vec<DVec3> {
        let at = |k: i32| f64::from(k).to_radians();
        (0..=180)
            .map(|k| DVec3::new(at(k).cos(), at(k).sin(), 0.0) * radius)
            .collect()
    };
    let all = arc(100.0);
    let few = thin(all.clone(), 0.4);
    assert!(few.len() < 60, "{}", few.len());
    assert_eq!((few[0], few[few.len() - 1]), (all[0], all[180]));
    for w in few.windows(2) {
        let middle = (w[0] + w[1]) / 2.0;
        assert!(100.0 - middle.length() <= 0.11);
    }
    // A small one keeps its form, whatever is asked.
    assert!(thin(arc(0.5), 10.0).len() >= 7);
    // Nothing is left out of what a small distance needs.
    assert_eq!(thin(all.clone(), 1e-9), all);
}
