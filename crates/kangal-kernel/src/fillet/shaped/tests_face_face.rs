// SPDX-License-Identifier: AGPL-3.0-or-later
//! The fillet between two faces (docs/design/fillet-options.md §6).

use super::super::tests::{bx, circle, close, corner_area, cyl, edge, integrated, solid_of};
use super::super::*;
use super::tests::{housing, taken};
use crate::boolean::{subtract, unite};
use crate::chamfer::{chamfer, ChamferSpec};
use crate::geom::Plane;
use crate::surface::Surface;
use std::f64::consts::PI;

/// The volume of `f` after checking it: valid, closed, and smooth into the
/// two `faces`.
fn exact(f: &Filleted, faces: [FaceId; 2]) -> f64 {
    let s = &f.solid;
    assert_eq!(check_solid(s), Ok(()));
    assert_eq!(crate::check::check_solid_deep(s), Ok(()));
    let round = (0..s.faces.len())
        .find(|&i| matches!(f.faces[i], FilletFace::Fillet { .. }))
        .expect("the round");
    let mut smooth = 0;
    for ce in s.faces[round].loops.iter().flatten() {
        let e = &s.edges[ce.edge];
        let beside = s.edge_faces(ce.edge).into_iter().find(
            |&g| matches!(f.faces[g], FilletFace::Input { face, .. } if faces.contains(&face)),
        );
        let Some(g) = beside else { continue };
        smooth += 1;
        for k in 0..=6 {
            let p = e.eval(e.t0 + (e.t1 - e.t0) * k as f64 / 6.0);
            let [a, b] = [round, g].map(|i| general::foot(&s.faces[i], p).1);
            assert!(a.dot(b) > 1.0 - 1e-9, "{a} {b} at {p}");
        }
    }
    assert!(smooth >= 2, "it touches both faces");
    integrated(s)
}

fn spec(radius: f64) -> FaceFillet {
    FaceFillet {
        radius,
        shape: SectionShape::Circular,
    }
}

/// The plane face of `s` at `at` along the axis `n`, facing along it.
fn flat(s: &Solid, n: [f64; 3], at: f64) -> FaceId {
    let n = DVec3::from(n);
    (0..s.faces.len())
        .find(|&f| {
            s.faces[f].plane().is_some_and(|p: Plane| {
                p.normal().dot(n) > 1.0 - 1e-9 && (p.origin.dot(n) - at).abs() < 1e-9
            })
        })
        .expect("such a face")
}

fn round(s: &Solid, radius: f64) -> FaceId {
    (0..s.faces.len())
        .find(|&f| matches!(s.faces[f].surface, Surface::Cylinder(c) if (c.radius - radius).abs() < 1e-9))
        .expect("such a cylinder")
}

/// Over a small chamfer the ball leaves what an edge fillet of the corner
/// would.
#[test]
fn the_ball_rolls_over_a_small_chamfer() {
    let s = bx([0.0; 3], [10.0, 8.0, 6.0]);
    let e = edge(&s, [0.0, 0.0, 6.0], [10.0, 0.0, 6.0]);
    let c = chamfer(&s, &[e], &ChamferSpec::symmetric(0.8))
        .unwrap()
        .solid;
    let faces = [
        flat(&c, [0.0, 0.0, 1.0], 6.0),
        flat(&c, [0.0, -1.0, 0.0], 0.0),
    ];
    for shape in [
        SectionShape::Circular,
        SectionShape::Conic(0.5),
        SectionShape::Curvature(0.5),
    ] {
        let f = fillet_faces(&c, faces, &FaceFillet { shape, ..spec(3.0) }).unwrap();
        close(
            exact(&f, faces),
            480.0 - 10.0 * taken(shape, 3.0, |_| 1.0),
            1e-9,
        );
        assert_eq!(f.solid.faces.len(), 7, "the chamfer went");
    }
    // Either order of the faces.
    let f = fillet_faces(&c, [faces[1], faces[0]], &spec(3.0)).unwrap();
    close(exact(&f, faces), 480.0 - 10.0 * corner_area(3.0), 1e-9);
    // Too small to reach over the chamfer.
    let e = fillet_faces(&c, faces, &spec(0.5)).unwrap_err();
    assert!(e.to_string().contains("too small"), "{e}");
}

/// Round a shaft's end: a closed path over the chamfer of its rim.
#[test]
fn the_ball_rolls_round_a_shaft_and_a_boss() {
    let s = cyl([0.0; 3], 10.0, 8.0);
    let rim = circle(&s, [0.0, 0.0, 8.0], 10.0);
    let c = chamfer(&s, &[rim], &ChamferSpec::symmetric(0.7))
        .unwrap()
        .solid;
    let faces = [flat(&c, [0.0, 0.0, 1.0], 8.0), round(&c, 10.0)];
    let f = fillet_faces(&c, faces, &spec(2.5)).unwrap();
    let off = 2.0 * PI * taken(SectionShape::Circular, 2.5, |x| 10.0 - x);
    close(exact(&f, faces), 800.0 * PI - off, 1e-7);
    assert_eq!(f.solid.faces.len(), 4);
    // The root of a boss with a groove around it: filled over.
    let plate = bx([-20.0, -20.0, -6.0], [40.0, 40.0, 6.0]);
    let boss = solid_of(unite(&plate, &cyl([0.0, 0.0, -1.0], 8.0, 16.0)));
    let ring = solid_of(subtract(
        &cyl([0.0, 0.0, -2.0], 9.5, 3.0),
        &cyl([0.0, 0.0, -3.0], 8.0, 6.0),
    ));
    let grooved = solid_of(subtract(&boss, &ring));
    let faces = [flat(&grooved, [0.0, 0.0, 1.0], 0.0), round(&grooved, 8.0)];
    let f = fillet_faces(&grooved, faces, &spec(4.0)).unwrap();
    let on = 2.0 * PI * taken(SectionShape::Circular, 4.0, |x| 8.0 + x);
    close(exact(&f, faces), integrated(&boss) + on, 1e-7);
}

/// A bracket whose wall stands back behind a step, and one with a slot
/// between floor and wall.
#[test]
fn the_ball_rolls_over_a_step_and_a_gap() {
    let floor = bx([0.0; 3], [40.0, 30.0, 6.0]);
    let wall = bx([0.0, 24.0, 0.0], [40.0, 6.0, 40.0]);
    let angle = solid_of(unite(&floor, &wall));
    let step = solid_of(unite(&angle, &bx([0.0, 22.5, 0.0], [40.0, 7.0, 7.0])));
    let slot = solid_of(subtract(&angle, &bx([-1.0, 22.0, 4.0], [42.0, 2.0, 10.0])));
    for s in [step, slot] {
        let up = flat(&s, [0.0, 0.0, 1.0], 6.0);
        let front = flat(&s, [0.0, -1.0, 0.0], -24.0);
        let f = fillet_faces(&s, [up, front], &spec(8.0)).unwrap();
        close(
            exact(&f, [up, front]),
            integrated(&angle) + 40.0 * corner_area(8.0),
            1e-9,
        );
    }
}

/// Faces that touch along an edge are filleted like that edge; and what
/// cannot be done is said.
#[test]
fn touching_faces_and_refusals() {
    let s = housing();
    let top = flat(&s, [0.0, 0.0, 1.0], 20.0);
    let front = flat(&s, [0.0, -1.0, 0.0], 0.0);
    // The wall runs on into its rounded corners: all the way round.
    let f = fillet_faces(&s, [top, front], &spec(3.0)).unwrap();
    let off = 136.0 * corner_area(3.0) + 2.0 * PI * taken(SectionShape::Circular, 3.0, |x| 8.0 - x);
    assert_eq!(check_solid(&f.solid), Ok(()));
    assert_eq!(crate::check::check_solid_deep(&f.solid), Ok(()));
    close(integrated(&f.solid), integrated(&s) - off, 1e-7);
    let b = bx([0.0; 3], [10.0, 8.0, 6.0]);
    let faces = [
        flat(&b, [0.0, 0.0, 1.0], 6.0),
        flat(&b, [0.0, -1.0, 0.0], 0.0),
    ];
    let f = fillet_faces(&b, faces, &spec(2.0)).unwrap();
    close(exact(&f, faces), 480.0 - 10.0 * corner_area(2.0), 1e-9);
    assert!(fillet_faces(&b, faces, &spec(6.5)).is_err());
    let apart = [
        flat(&b, [0.0, 0.0, 1.0], 6.0),
        flat(&b, [0.0, 0.0, -1.0], 0.0),
    ];
    assert!(fillet_faces(&b, apart, &spec(2.0)).is_err());
    assert!(fillet_faces(&b, [faces[0]; 2], &spec(2.0)).is_err());
}
