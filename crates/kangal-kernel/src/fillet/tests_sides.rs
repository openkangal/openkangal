// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fillets along closed chains whose sides are several faces meeting
//! smoothly (docs/design/fillet-general.md §8).

use super::*;
use crate::bspline::Bspline;
use crate::loft::{loft, LoftSection, LoftSpec};
use std::f64::consts::TAU;

fn circle(z: f64, r: f64) -> LoftSection {
    let c = Bspline::circle_arc(DVec3::Z * z, DVec3::X, DVec3::Y, r, 0.0, TAU).unwrap();
    LoftSection::new(vec![c])
}

/// The bottle-bottom rim: a lofted frustum (R30 at the bottom, R20 60 up) whose
/// side is cut into several faces meeting smoothly. The rim is filleted all
/// around as one swept face; it removes about the corner section turned about
/// the axis (Pappus, the centroid within 4 % of the rim radius).
#[test]
fn the_rim_of_a_lofted_frustum_is_filleted_across_its_side_faces() {
    let l = loft(
        &[circle(0.0, 30.0), circle(60.0, 20.0)],
        &LoftSpec::default(),
    )
    .unwrap();
    let s = &l.solid;
    let rim: Vec<EdgeId> = (0..s.edges.len())
        .filter(|&e| {
            !s.edges[e].seam
                && s.vertices[s.edges[e].start].z.abs() < 1e-9
                && s.vertices[s.edges[e].end].z.abs() < 1e-9
        })
        .collect();
    assert!(!rim.is_empty());
    let exact = |s: &Solid| {
        crate::measure::solid_properties(s)
            .expect("measurable")
            .volume
    };
    let v0 = exact(s);
    let r = fillet_with(
        s,
        &rim,
        1.5,
        &FilletOptions {
            minimal: true,
            ..FilletOptions::default()
        },
    )
    .unwrap_or_else(|e| panic!("{e}"));
    super::tests::valid_with(s, &r, false);
    let v1 = exact(&r.solid);
    // The interior angle between the bottom and the side.
    let theta = std::f64::consts::FRAC_PI_2 - (10.0f64 / 60.0).atan();
    let area = 1.5f64.powi(2) * (1.0 / (theta / 2.0).tan() - (std::f64::consts::PI - theta) / 2.0);
    let ring = TAU * 30.0 * area;
    assert!(
        ((v0 - v1) - ring).abs() < 0.04 * ring,
        "removed {} vs {ring}",
        v0 - v1
    );
}
