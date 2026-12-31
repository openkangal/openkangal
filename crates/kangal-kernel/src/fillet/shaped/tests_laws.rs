// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fillets whose size changes along the edge: a radius given at places with
//! any section and limits, and as far as kept edges
//! (docs/design/fillet-options.md §2, §10).

use super::super::tests::*;
use super::super::*;
use super::tests::{shaped, taken};
use super::tests_limits::{at, over, stops};
use std::f64::consts::PI;

/// The radius from 2 to 6 along the edge at the front of a block.
fn growing(shape: SectionShape) -> (Solid, EdgeId, FilletSpec) {
    let s = over(&[[0.0, 0.0], [40.0, 0.0], [40.0, 30.0], [0.0, 30.0]], 20.0);
    let e = edge(&s, [0.0, 0.0, 20.0], [40.0, 0.0, 20.0]);
    let law = VariableRadius {
        radius: 2.0,
        points: vec![(DVec3::new(40.0, 0.0, 20.0), 6.0)],
        law: LawKind::Linear,
    };
    let spec = FilletSpec {
        law: Some(law),
        ..shaped(2.0, shape)
    };
    (s, e, spec)
}

/// The mean of the radius' square along `[a, b]` of the edge.
fn mean_square(a: f64, b: f64) -> f64 {
    let r = |x: f64| 2.0 + 0.1 * x;
    (r(a).powi(2) + r(a) * r(b) + r(b).powi(2)) / 3.0
}

#[test]
fn a_radius_that_grows_has_every_section_and_stops_at_a_limit() {
    for shape in [SectionShape::Circular, SectionShape::Conic(0.6)] {
        let (s, e, spec) = growing(shape);
        let one = taken(shape, 1.0, |_| 1.0);
        let f = fillet_spec(&s, &[e], &spec).unwrap();
        assert_eq!(check_solid(&f.solid), Ok(()));
        let off = 40.0 * mean_square(0.0, 40.0) * one;
        close(integrated(&f.solid), 24000.0 - off, 1e-7);
        let limited = FilletSpec {
            limits: vec![at([10.0, 0.0, 20.0], false)],
            ..spec
        };
        let f = fillet_spec(&s, &[e], &limited).unwrap();
        assert_eq!(check_solid(&f.solid), Ok(()));
        assert_eq!(stops(&f), 1);
        let v = 24000.0 - integrated(&f.solid);
        let kept = [
            30.0 * mean_square(10.0, 40.0) * one,
            10.0 * mean_square(0.0, 10.0) * one,
        ];
        assert!(
            kept.iter().any(|k| (v - k).abs() < 1e-3 * k),
            "{v} is neither side {kept:?}"
        );
    }
}

/// A land in front of a boss that narrows from 6 to 3: the fillet of the
/// block's edge reaches the boss' foot everywhere.
#[test]
fn a_fillet_reaches_up_to_a_slanting_edge() {
    let base = over(&[[0.0, 0.0], [40.0, 0.0], [40.0, 30.0], [0.0, 30.0]], 20.0);
    let boss = over(&[[0.0, 6.0], [40.0, 3.0], [40.0, 30.0], [0.0, 30.0]], 28.0);
    let s = solid_of(crate::boolean::unite(&base, &boss));
    let e = edge(&s, [0.0, 0.0, 20.0], [40.0, 0.0, 20.0]);
    let foot = edge(&s, [0.0, 6.0, 20.0], [40.0, 3.0, 20.0]);
    let spec = FilletSpec {
        size: FilletSize::Hold,
        keep: vec![foot],
        ..FilletSpec::new(1.0)
    };
    let f = fillet_spec(&s, &[e], &spec).unwrap();
    assert_eq!(check_solid(&f.solid), Ok(()));
    // The square of the width along the edge, and the corner of a circle.
    let off = 40.0 * (36.0 + 18.0 + 9.0) / 3.0 * (1.0 - 0.25 * PI);
    close(integrated(&f.solid), integrated(&s) - off, 1e-7);
    let none = FilletSpec {
        keep: Vec::new(),
        ..spec
    };
    let e = fillet_spec(&s, &[e], &none).unwrap_err();
    assert!(e.to_string().contains("edges to keep"), "{e}");
}
