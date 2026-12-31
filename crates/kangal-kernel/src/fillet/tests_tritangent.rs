// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tritangent fillets (docs/design/fillet-variable.md §7): the full round over
//! the top of a rib on a bracket's base plate.

use super::tests::{bx, close, fillets, seg, solid_of, surfaces, valid};
use super::*;
use crate::measure::solid_properties;
use crate::prism::prism;
use crate::profile::{find_loops, regions};
use crate::surface::Surface;
use glam::DVec3;
use std::f64::consts::PI;

fn exact_volume(s: &Solid) -> f64 {
    solid_properties(s).expect("measurable").volume
}

/// The planar face of `s` through `p` with outward normal `n`.
fn face_at(s: &Solid, p: [f64; 3], n: [f64; 3]) -> FaceId {
    let (p, n) = (DVec3::from(p), DVec3::from(n));
    (0..s.faces.len())
        .find(|&f| {
            let face = &s.faces[f];
            let uv = face.surface.project(p);
            matches!(face.surface, Surface::Plane(_))
                && face.normal(uv).dot(n) > 1.0 - 1e-9
                && face.surface.eval(uv).distance(p) < 1e-9
        })
        .unwrap_or_else(|| panic!("no face at {p} along {n}"))
}

/// A bracket: a base plate 80 × 40 × 8 and a rib 6 thick (y 17..23), 22
/// high, from x = 10 to x = 70 (free ends).
fn bracket() -> Solid {
    solid_of(crate::boolean::unite(
        &bx([0.0; 3], [80.0, 40.0, 8.0]),
        &bx([10.0, 17.0, 8.0], [60.0, 6.0, 22.0]),
    ))
}

#[test]
fn the_top_of_a_rib_becomes_a_full_round() {
    let s = bracket();
    let v0 = exact_volume(&s);
    let front = face_at(&s, [40.0, 17.0, 20.0], [0.0, -1.0, 0.0]);
    let back = face_at(&s, [40.0, 23.0, 20.0], [0.0, 1.0, 0.0]);
    let top = face_at(&s, [40.0, 20.0, 30.0], [0.0, 0.0, 1.0]);
    let r = fillet_tritangent(&s, [front, back], top).unwrap_or_else(|e| panic!("{e}"));
    valid(&s, &r);
    // The corners above the round's axis go: w·r − π r²/2 per unit length.
    let (w, rad, len) = (6.0, 3.0, 60.0);
    close(
        exact_volume(&r.solid),
        v0 - (w * rad - PI * rad * rad / 2.0) * len,
        1e-9,
    );
    assert_eq!(fillets(&r), 1);
    let round = surfaces(&r, |f| matches!(f, FilletFace::Fillet { .. }));
    let Surface::Cylinder(c) = &round[0] else {
        panic!("a cylinder, not {:?}", round[0]);
    };
    assert!((c.radius - rad).abs() < 1e-12);
    assert!((c.frame.origin.y - 20.0).abs() < 1e-9 && (c.frame.origin.z - 27.0).abs() < 1e-9);
    // The top is gone; the sides stay, trimmed.
    assert!(!r.faces.contains(&FilletFace::Input {
        face: top,
        modified: true
    }));
    assert!(!r.faces.contains(&FilletFace::Input {
        face: top,
        modified: false
    }));
    assert_eq!(r.solid.faces.len(), s.faces.len());
}

#[test]
fn a_rib_running_into_a_wall_rounds_up_to_the_wall() {
    // The rib from x = 10 to the wall at x = 70 (a block 10 thick, 40 high).
    let s = solid_of(crate::boolean::unite(
        &bracket(),
        &bx([70.0, 0.0, 8.0], [10.0, 40.0, 32.0]),
    ));
    let v0 = exact_volume(&s);
    let front = face_at(&s, [40.0, 17.0, 20.0], [0.0, -1.0, 0.0]);
    let back = face_at(&s, [40.0, 23.0, 20.0], [0.0, 1.0, 0.0]);
    let top = face_at(&s, [40.0, 20.0, 30.0], [0.0, 0.0, 1.0]);
    let r = fillet_tritangent(&s, [front, back], top).unwrap_or_else(|e| panic!("{e}"));
    valid(&s, &r);
    close(
        exact_volume(&r.solid),
        v0 - (6.0 * 3.0 - PI * 9.0 / 2.0) * 60.0,
        1e-9,
    );
}

/// A rib over y with the half widths `foot` at its foot and `top` at its top,
/// 22 high, its ends leaning out by `lean`, on the bracket's plate.
fn drafted(foot: f64, top: f64, lean: f64) -> Solid {
    let (z0, z1) = (8.0, 30.0);
    // The section from the plate's middle up, so that the rib grows into it.
    let at = |z: f64| foot + (top - foot) * (z - z0) / (z1 - z0);
    let side = [
        seg((20.0 - at(4.0), 4.0), (20.0 + at(4.0), 4.0)),
        seg((20.0 + at(4.0), 4.0), (20.0 + top, z1)),
        seg((20.0 + top, z1), (20.0 - top, z1)),
        seg((20.0 - top, z1), (20.0 - at(4.0), 4.0)),
    ];
    let plane = Plane {
        origin: DVec3::new(5.0, 0.0, 0.0),
        x: DVec3::Y,
        y: DVec3::Z,
    };
    let rib = prism(&plane, &regions(&find_loops(&side, 1e-6)), 0.0, 70.0).0;
    // Its ends, cut by a trapezium in the plane of x and z.
    let ends = [
        seg((10.0 - lean, 0.0), (70.0 + lean, 0.0)),
        seg((70.0 + lean, 0.0), (70.0, z1)),
        seg((70.0, z1), (10.0, z1)),
        seg((10.0, z1), (10.0 - lean, 0.0)),
    ];
    let plane = Plane {
        origin: DVec3::new(0.0, 40.0, 0.0),
        x: DVec3::X,
        y: DVec3::Z,
    };
    let block = prism(&plane, &regions(&find_loops(&ends, 1e-6)), 0.0, 40.0).0;
    let rib = solid_of(crate::boolean::intersect(&rib, &block));
    solid_of(crate::boolean::unite(
        &bx([0.0; 3], [80.0, 40.0, 8.0]),
        &rib,
    ))
}

/// Sides that lean in by the draft: the round touches them below its middle,
/// and its radius is that of the circle in the wedge.
#[test]
fn a_drafted_rib_gets_a_round_too() {
    let s = drafted(4.0, 2.5, 0.0);
    let faces = |s: &Solid| {
        let n = DVec3::new(0.0, 22.0, 1.5).normalize();
        [
            face_at(s, [40.0, 17.5, 30.0], [0.0, -n.y, n.z]),
            face_at(s, [40.0, 22.5, 30.0], [0.0, n.y, n.z]),
            face_at(s, [40.0, 20.0, 30.0], [0.0, 0.0, 1.0]),
        ]
    };
    let [front, back, top] = faces(&s);
    let r = fillet_tritangent(&s, [front, back], top).unwrap_or_else(|e| panic!("{e}"));
    valid(&s, &r);
    // A corner of the section turns by 90 degrees less the draft d; the
    // tangents from it to the circle are half the top long.
    let d = (1.5f64 / 22.0).atan();
    let turn = PI / 2.0 - d;
    let rad = 2.5 / (0.5 * turn).tan();
    let round = surfaces(&r, |f| matches!(f, FilletFace::Fillet { .. }));
    let Surface::Cylinder(c) = &round[0] else {
        panic!("a cylinder, not {:?}", round[0]);
    };
    close(c.radius, rad, 1e-9);
    // Each corner loses the kite between the two contacts less the sector.
    let gone = 2.0 * (rad * 2.5 - 0.5 * rad * rad * turn) * 60.0;
    close(exact_volume(&s) - exact_volume(&r.solid), gone, 1e-9);
}

/// Ends that lean out under the top: the round runs on over them and is cut
/// off by the end faces.
#[test]
fn a_round_runs_out_over_leaning_ends() {
    let s = drafted(3.0, 3.0, 3.0);
    let front = face_at(&s, [40.0, 17.0, 20.0], [0.0, -1.0, 0.0]);
    let back = face_at(&s, [40.0, 23.0, 20.0], [0.0, 1.0, 0.0]);
    let top = face_at(&s, [40.0, 20.0, 30.0], [0.0, 0.0, 1.0]);
    let r = fillet_tritangent(&s, [front, back], top).unwrap_or_else(|e| panic!("{e}"));
    valid(&s, &r);
    assert_eq!(r.solid.faces.len(), s.faces.len());
    // At the depth h under the top the rib is 60 + 2 h / 10 long; over the
    // section that goes, the area is 9 (2 - pi/2) and the moment of h is
    // that of the strip less that of the half disc.
    let area = 9.0 * (2.0 - PI / 2.0);
    let moment = 27.0 - (3.0 * 9.0 * PI / 2.0 - 2.0 / 3.0 * 27.0);
    let gone = 60.0 * area + 0.2 * moment;
    close(exact_volume(&s) - exact_volume(&r.solid), gone, 1e-9);
}

#[test]
fn faces_that_are_not_a_rib_are_refused_in_words() {
    let s = bracket();
    let front = face_at(&s, [40.0, 17.0, 20.0], [0.0, -1.0, 0.0]);
    let top = face_at(&s, [40.0, 20.0, 30.0], [0.0, 0.0, 1.0]);
    let end = face_at(&s, [10.0, 20.0, 20.0], [-1.0, 0.0, 0.0]);
    let e = fillet_tritangent(&s, [front, end], top).unwrap_err();
    assert!(e.to_string().contains("one direction"), "{e}");
    let e = fillet_tritangent(&s, [front, front], top).unwrap_err();
    assert!(e.to_string().contains("three faces"), "{e}");
    // A rib lower than half its width: the round does not fit.
    let low = solid_of(crate::boolean::unite(
        &bx([0.0; 3], [80.0, 40.0, 8.0]),
        &bx([10.0, 17.0, 8.0], [60.0, 6.0, 2.0]),
    ));
    let front = face_at(&low, [40.0, 17.0, 9.0], [0.0, -1.0, 0.0]);
    let back = face_at(&low, [40.0, 23.0, 9.0], [0.0, 1.0, 0.0]);
    let top = face_at(&low, [40.0, 20.0, 10.0], [0.0, 0.0, 1.0]);
    assert!(matches!(
        fillet_tritangent(&low, [front, back], top),
        Err(FilletError::DoesNotFit { .. })
    ));
}
