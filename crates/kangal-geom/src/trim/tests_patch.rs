// SPDX-License-Identifier: AGPL-3.0-or-later
//! Grids on free-form faces bounded by a rectangle of their parameters.

use super::patch::patch;
use super::*;
use crate::bspline::{BsplineSurface, Patch};
use crate::geom::Frame;
use crate::surface::Torus;
use std::collections::HashSet;

/// A quarter turn of a bent tube, half round, as a free-form surface.
fn bent(major: f64, minor: f64) -> BsplineSurface {
    let torus = Surface::Torus(Torus {
        frame: Frame::WORLD,
        major,
        minor,
    });
    let made: Patch = BsplineSurface::from_surface(&torus, [0.0, FRAC_PI_2], [0.0, PI]).unwrap();
    made.surface
}

/// The border of the whole patch with so many samples on its sides, the
/// opposite ones unlike each other.
fn border(b: &BsplineSurface, samples: [usize; 4]) -> Vec<(DVec2, DVec3)> {
    let [[u0, u1], [v0, v1]] = b.domain();
    let corners = [(u0, v0), (u1, v0), (u1, v1), (u0, v1)].map(|(u, v)| DVec2::new(u, v));
    let side = |k: usize| {
        let (from, to, n) = (corners[k], corners[(k + 1) % 4], samples[k]);
        (0..n).map(move |i| from.lerp(to, i as f64 / n as f64))
    };
    (0..4).flat_map(side).map(|uv| (uv, b.eval(uv))).collect()
}

fn area(tris: &[[DVec3; 3]]) -> f64 {
    let twice = |t: &[DVec3; 3]| (t[1] - t[0]).cross(t[2] - t[0]).length();
    tris.iter().map(|t| 0.5 * twice(t)).sum()
}

/// Few triangles, every sample of the border used as it is, and near enough
/// to the surface.
#[test]
fn a_bent_tube_gets_a_light_grid_on_its_own_border() {
    let b = bent(40.0, 1.15);
    let surface = Surface::Bspline(std::sync::Arc::new(b.clone()));
    let ring = border(&b, [31, 40, 17, 33]);
    let tris = patch(&surface, &b, &[ring.clone()], false, 64.into()).expect("a grid");
    println!("{} triangles", tris.len());
    assert!(tris.len() < 4_000, "{}", tris.len());
    let key = |p: DVec3| p.to_array().map(f64::to_bits);
    let mut sides = HashSet::new();
    for t in &tris {
        for k in 0..3 {
            assert!(sides.insert((key(t[k]), key(t[(k + 1) % 3]))), "used twice");
        }
    }
    let open: HashSet<_> = (sides.iter())
        .filter(|(a, b)| !sides.contains(&(*b, *a)))
        .copied()
        .collect();
    let n = ring.len();
    let want = (0..n).map(|i| (key(ring[i].1), key(ring[(i + 1) % n].1)));
    assert_eq!(open, want.collect::<HashSet<_>>());
    let cap: f64 = 5e-4 * 40.0;
    for t in &tris {
        let middle = (t[0] + t[1] + t[2]) / 3.0;
        // A triangle on a chord of the border is no nearer than the chord.
        let chord = (0..3)
            .map(|k| (t[k], t[(k + 1) % 3]))
            .filter(|(a, b)| open.contains(&(key(*a), key(*b))))
            .map(|(a, b)| surface.distance((a + b) / 2.0))
            .fold(0.0, f64::max);
        let off = surface.distance(middle);
        assert!(off < cap.max(chord), "{middle}: {off} {chord}");
        let normal = (t[1] - t[0]).cross(t[2] - t[0]);
        let of_surface = b.normal(b.project(middle));
        assert!(normal.dot(of_surface) > 0.0, "a triangle faces in");
    }
    // Half the outside of the tube, by the rule of Pappus.
    let want = FRAC_PI_2 * 40.0 * PI * 1.15;
    let got = area(&tris);
    assert!((got - want).abs() < 4e-3 * want, "{got} {want}");
}

/// The other side of a face, its border run the other way.
#[test]
fn a_reversed_face_has_its_triangles_turned() {
    let b = bent(40.0, 1.15);
    let surface = Surface::Bspline(std::sync::Arc::new(b.clone()));
    let mut ring = border(&b, [16; 4]);
    let one = patch(&surface, &b, &[ring.clone()], false, 32.into()).unwrap();
    ring.reverse();
    let other = patch(&surface, &b, &[ring], true, 32.into()).unwrap();
    assert_eq!(one.len(), other.len());
    let volume = |tris: &[[DVec3; 3]]| -> f64 {
        tris.iter().map(|t| t[0].dot(t[1].cross(t[2]))).sum::<f64>()
    };
    let (one, other) = (volume(&one), volume(&other));
    assert!((one + other).abs() < 1e-9 * one.abs(), "{one} {other}");
}

/// What is no rectangle, or has a side of one point, is left to the
/// refinement.
#[test]
fn other_borders_are_left_alone() {
    let b = bent(40.0, 1.15);
    let surface = Surface::Bspline(std::sync::Arc::new(b.clone()));
    let whole = border(&b, [16; 4]);
    let mut dented = whole.clone();
    let uv = dented[20].0 - DVec2::new(0.1 * (b.domain()[0][1] - b.domain()[0][0]), 0.0);
    dented[20] = (uv, b.eval(uv));
    assert!(patch(&surface, &b, &[dented], false, 64.into()).is_none());
    let mut pointed = whole.clone();
    for q in &mut pointed[16..32] {
        q.1 = whole[16].1;
    }
    pointed[32].1 = whole[16].1;
    assert!(patch(&surface, &b, &[pointed], false, 64.into()).is_none());
    assert!(patch(&surface, &b, &[whole.clone(), whole], false, 64.into()).is_none());
}
