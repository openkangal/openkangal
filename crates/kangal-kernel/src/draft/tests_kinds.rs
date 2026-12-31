// SPDX-License-Identifier: AGPL-3.0-or-later
//! Drafts from a reflect line and with an angle that varies
//! (docs/design/draft_angle.md §1.5, §1.6): volumes against hand values.

use super::tests::*;
use super::*;
use crate::fillet::fillet;
use crate::primitive::make_cylinder;
use std::f64::consts::PI;

/// Simpson's rule over `[a, b]`.
fn integral(a: f64, b: f64, f: impl Fn(f64) -> f64) -> f64 {
    let n = 2000;
    let h = (b - a) / n as f64;
    let weight = |k: usize| match k {
        0 => 1.0,
        k if k == n => 1.0,
        k if k % 2 == 1 => 4.0,
        _ => 2.0,
    };
    (0..=n)
        .map(|k| weight(k) * f(a + h * k as f64))
        .sum::<f64>()
        * h
        / 3.0
}

/// A box 40 x 30 x 20 whose top edge at `x = 0` has a round of 3.
fn rounded() -> (Solid, FaceId) {
    let s = bx([0.0; 3], [40.0, 30.0, 20.0]);
    let mid = DVec3::new(0.0, 15.0, 20.0);
    let e = (0..s.edges.len())
        .find(|&e| {
            s.edges[e]
                .eval(0.5 * (s.edges[e].t0 + s.edges[e].t1))
                .distance(mid)
                < 1e-9
        })
        .unwrap();
    let s = fillet(&s, &[e], 3.0).unwrap().solid;
    let round = curved_faces(&s)[0];
    (s, round)
}

#[test]
fn a_flat_wall_turns_about_its_round() {
    let (s, round) = rounded();
    for angle in [5.0_f64, 12.0, -4.0].map(f64::to_radians) {
        let spec = DraftSpec::from_rounds(vec![round], angle, DVec3::Z);
        let v = valid(&draft(&s, &spec).unwrap());
        // The section left of the round's centre at (3, 17).
        let foot = 3.0 - (3.0 + 17.0 * angle.sin()) / angle.cos();
        let touch = (3.0 - 3.0 * angle.cos(), 17.0 + 3.0 * angle.sin());
        let corners = [(3.0, 0.0), (3.0, 17.0), touch, (foot, 0.0)];
        let twice: f64 = (0..4)
            .map(|i| {
                let (a, b) = (corners[i], corners[(i + 1) % 4]);
                a.0 * b.1 - b.0 * a.1
            })
            .sum();
        let section = 37.0 * 20.0 + 0.5 * twice + 4.5 * (0.5 * PI - angle);
        close(v, 30.0 * section, 1e-9);
    }
}

#[test]
fn a_boss_turns_about_the_round_of_its_rim() {
    let s = make_cylinder(&at(0.0, 0.0, 0.0), 10.0, 20.0).unwrap();
    let rim = (0..s.edges.len())
        .find(|&e| !s.edges[e].seam && s.edges[e].eval(s.edges[e].t0).z > 19.0)
        .unwrap();
    let s = fillet(&s, &[rim], 3.0).unwrap().solid;
    let round = (0..s.faces.len())
        .find(|&f| matches!(s.faces[f].surface, Surface::Torus(_)))
        .unwrap();
    let angle = 6.0_f64.to_radians();
    let spec = DraftSpec::from_rounds(vec![round], angle, DVec3::Z);
    let v = valid(&draft(&s, &spec).unwrap());
    let (r, z) = (7.0 + 3.0 * angle.cos(), 17.0 + 3.0 * angle.sin());
    let foot = r + z * angle.tan();
    let wall = PI * z / 3.0 * (r * r + r * foot + foot * foot);
    let top = integral(angle, 0.5 * PI, |a| {
        PI * (7.0 + 3.0 * a.cos()).powi(2) * 3.0 * a.cos()
    });
    close(v, wall + top, 1e-9);
}

#[test]
fn a_round_without_a_wall_is_named() {
    let (s, _) = rounded();
    let flat = plane_face(&s, [40.0, 0.0, 0.0], [1.0, 0.0, 0.0]);
    let spec = DraftSpec::from_rounds(vec![flat], 0.1, DVec3::Z);
    assert!(matches!(
        draft(&s, &spec),
        Err(DraftError::UnsupportedSurface { face, .. }) if face == flat
    ));
}

#[test]
fn a_wall_leans_by_the_angles_of_its_places() {
    let s = bx([0.0; 3], [40.0, 30.0, 20.0]);
    let wall = plane_face(&s, [0.0; 3], [-1.0, 0.0, 0.0]);
    let (a, b) = (3.0_f64.to_radians(), 8.0_f64.to_radians());
    // One angle at an end of the neutral line; the other end takes the
    // draft's own.
    let spec = DraftSpec::new(vec![wall], a, level(0.0))
        .with_pull(DVec3::Z)
        .with_point(DVec3::new(0.0, 30.0, 0.0), b);
    let v = valid(&draft(&s, &spec).unwrap());
    let off = integral(0.0, 1.0, |t| {
        200.0 * (a + (b - a) * t.powi(3) * (10.0 - 15.0 * t + 6.0 * t * t)).tan() * 30.0
    });
    close(v, 24000.0 - off, 1e-7);
    // The same angle everywhere is the plain draft.
    let even = DraftSpec::new(vec![wall], a, level(0.0))
        .with_pull(DVec3::Z)
        .with_point(DVec3::new(0.0, 12.0, 0.0), a);
    let v = valid(&draft(&s, &even).unwrap());
    close(v, 24000.0 - 6000.0 * a.tan(), 1e-8);
}
