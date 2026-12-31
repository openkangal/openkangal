// SPDX-License-Identifier: AGPL-3.0-or-later
//! Variable radius fillets (docs/design/fillet-variable.md). Volumes are
//! checked against reference values (the cases `du1_*` and
//! `q10b_step_variable_fillet`) and against independent integrals of the
//! radius law: a straight right-angled edge loses or gains (1 − π/4)·r²
//! per unit length, a rim of a boss the same section turned about its axis.

use super::tests::{bx, close, solid_of, v3, valid};
use super::*;
use crate::boolean::subtract;
use crate::measure::solid_properties;
use crate::primitive::make_cylinder;
use std::f64::consts::{FRAC_PI_4, PI};

fn exact_volume(s: &Solid) -> f64 {
    solid_properties(s).expect("measurable").volume
}

/// The edge through the points `a` and `b` (its ends, either direction).
fn edge_between(s: &Solid, a: [f64; 3], b: [f64; 3]) -> EdgeId {
    super::tests::edge(s, a, b)
}

fn law(points: &[([f64; 3], f64)], kind: LawKind) -> VariableRadius {
    VariableRadius {
        radius: 5.0,
        points: points.iter().map(|&(p, r)| (v3(p), r)).collect(),
        law: kind,
    }
}

/// The reference block: 60 × 40 × 20, its edge at x = 60, y = 0 from 3 at the
/// bottom to 8 at the top, with `mid` points between.
fn block_case(kind: LawKind, mid: &[([f64; 3], f64)]) -> f64 {
    let s = bx([0.0; 3], [60.0, 40.0, 20.0]);
    let e = edge_between(&s, [60.0, 0.0, 0.0], [60.0, 0.0, 20.0]);
    let mut pts = vec![([60.0, 0.0, 0.0], 3.0), ([60.0, 0.0, 20.0], 8.0)];
    pts.extend_from_slice(mid);
    let r = fillet_variable(&s, &[e], &law(&pts, kind), &FilletOptions::default())
        .unwrap_or_else(|e| panic!("{e}"));
    valid(&s, &r);
    assert_eq!(r.solid.faces.len(), 7);
    assert_eq!(r.solid.edges.len(), 15);
    assert_eq!(r.solid.vertices.len(), 10);
    exact_volume(&r.solid)
}

#[test]
fn a_block_edge_from_three_to_eight_is_as_measured() {
    // du1_variable_linear, q10b_step_variable_fillet.
    close(block_case(LawKind::Linear, &[]), 47_861.222_958_954_6, 2e-7);
    close(block_case(LawKind::Cubic, &[]), 47_854.952_088_175_6, 2e-7);
}

#[test]
fn a_point_between_keeps_near_the_measured() {
    // du1_variable_cubic_point, du1_variable_linear_point,
    // du1_variable_cubic_quarter: the reference law between points is matched in
    // its slopes, not exactly in its curvature (the law module's notes).
    let at = |z: f64, r: f64| ([60.0, 0.0, z], r);
    close(
        block_case(LawKind::Cubic, &[at(10.0, 4.0)]),
        47_885.551_905_143,
        1e-6,
    );
    close(
        block_case(LawKind::Linear, &[at(10.0, 4.0)]),
        47_899.657_661_400_1,
        1e-5,
    );
    close(
        block_case(LawKind::Cubic, &[at(5.0, 6.0)]),
        47_799.027_098_265_9,
        2e-5,
    );
}

/// ∫ r(s)² ds of a law along a straight edge of length `len`.
fn square_integral(points: &[(f64, f64)], kind: LawKind, len: f64) -> f64 {
    let law = RadiusLaw::new(points, kind, None).unwrap();
    let n = 20_000;
    (0..n)
        .map(|i| law.radius((i as f64 + 0.5) / n as f64 * len).powi(2))
        .sum::<f64>()
        * len
        / n as f64
}

/// A cast housing: a 90 × 70 × 45 box hollowed from the top by a 70 × 50
/// pocket 35 deep. Its four outer corners run from 4 at the floor to 10 at
/// the top (cubic), the pocket's four inner corners from 6 at the bottom
/// to 2 at the top (linear): material removed outside, added inside.
#[test]
fn a_cast_housing_gets_variable_corner_rounds_outside_and_in() {
    let outer = bx([0.0; 3], [90.0, 70.0, 45.0]);
    let pocket = bx([10.0, 10.0, 10.0], [70.0, 50.0, 40.0]);
    let s = solid_of(subtract(&outer, &pocket));
    let before = exact_volume(&s);
    let corners = [[0.0, 0.0], [90.0, 0.0], [90.0, 70.0], [0.0, 70.0]];
    let edges: Vec<EdgeId> = corners
        .iter()
        .map(|c| edge_between(&s, [c[0], c[1], 0.0], [c[0], c[1], 45.0]))
        .collect();
    let mut pts = Vec::new();
    for c in corners {
        pts.push(([c[0], c[1], 0.0], 4.0));
        pts.push(([c[0], c[1], 45.0], 10.0));
    }
    let r = fillet_variable(
        &s,
        &edges,
        &law(&pts, LawKind::Cubic),
        &FilletOptions::default(),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    valid(&s, &r);
    let k = 1.0 - FRAC_PI_4;
    let out = 4.0 * k * square_integral(&[(0.0, 4.0), (45.0, 10.0)], LawKind::Cubic, 45.0);
    close(exact_volume(&r.solid), before - out, 1e-7);
    // The pocket's corners, on the result.
    let s2 = r.solid.clone();
    let inner = [[10.0, 10.0], [80.0, 10.0], [80.0, 60.0], [10.0, 60.0]];
    let edges: Vec<EdgeId> = inner
        .iter()
        .map(|c| edge_between(&s2, [c[0], c[1], 10.0], [c[0], c[1], 45.0]))
        .collect();
    let mut pts = Vec::new();
    for c in inner {
        pts.push(([c[0], c[1], 10.0], 6.0));
        pts.push(([c[0], c[1], 45.0], 2.0));
    }
    let r2 = fillet_variable(
        &s2,
        &edges,
        &law(&pts, LawKind::Linear),
        &FilletOptions::default(),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    valid(&s2, &r2);
    let added = 4.0 * k * square_integral(&[(0.0, 6.0), (35.0, 2.0)], LawKind::Linear, 35.0);
    close(exact_volume(&r2.solid), before - out + added, 1e-7);
    assert_eq!(r2.solid.faces.len(), s.faces.len() + 8);
}

/// The rim of a boss (radius 20, height 10): radius 2 at the seam and 4
/// opposite. Each meridian plane holds the section of its radius, so the
/// removed volume is ∫ (1 − π/4)·r²·(R − c·r) dθ with the centroid of the
/// corner region c·r from the wall, c = (10 − 3π) / (12 − 3π).
#[test]
fn a_boss_rim_varies_around_the_loop() {
    let s = make_cylinder(&crate::geom::Frame::WORLD, 20.0, 10.0).unwrap();
    let rim = (0..s.edges.len())
        .find(|&e| !s.edges[e].seam && s.vertices[s.edges[e].start].z > 5.0)
        .unwrap();
    let pts = vec![(v3([20.0, 0.0, 10.0]), 2.0), (v3([-20.0, 0.0, 10.0]), 4.0)];
    let radii = VariableRadius {
        radius: 3.0,
        points: pts,
        law: LawKind::Cubic,
    };
    let r = fillet_variable(&s, &[rim], &radii, &FilletOptions::default())
        .unwrap_or_else(|e| panic!("{e}"));
    valid(&s, &r);
    let len = 2.0 * PI * 20.0;
    let law = RadiusLaw::new(&[(0.0, 2.0), (0.5 * len, 4.0)], LawKind::Cubic, Some(len)).unwrap();
    let c = (10.0 - 3.0 * PI) / (12.0 - 3.0 * PI);
    let n = 20_000;
    let removed: f64 = (0..n)
        .map(|i| {
            let th = (i as f64 + 0.5) / n as f64 * 2.0 * PI;
            let r = law.radius(th * 20.0);
            (1.0 - FRAC_PI_4) * r * r * (20.0 - c * r)
        })
        .sum::<f64>()
        * 2.0
        * PI
        / n as f64;
    close(exact_volume(&r.solid), PI * 400.0 * 10.0 - removed, 1e-7);
}

#[test]
fn a_radius_too_large_for_the_face_does_not_fit() {
    let s = bx([0.0; 3], [60.0, 40.0, 20.0]);
    let e = edge_between(&s, [60.0, 0.0, 0.0], [60.0, 0.0, 20.0]);
    let pts = [([60.0, 0.0, 0.0], 3.0), ([60.0, 0.0, 20.0], 45.0)];
    let r = fillet_variable(
        &s,
        &[e],
        &law(&pts, LawKind::Cubic),
        &FilletOptions::default(),
    );
    assert!(matches!(r, Err(FilletError::DoesNotFit { .. })), "{r:?}");
    // A point off the edges is named.
    let pts = [([30.0, 0.0, 20.0], 3.0)];
    let r = fillet_variable(
        &s,
        &[e],
        &law(&pts, LawKind::Cubic),
        &FilletOptions::default(),
    );
    assert!(matches!(r, Err(FilletError::Unsupported { .. })), "{r:?}");
}
