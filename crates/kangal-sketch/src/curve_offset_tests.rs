// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of `curve_offset` (docs/design/spline.md, "Offset").

use super::*;

fn blob(closed: bool) -> SketchEntity {
    SketchEntity::Spline {
        points: vec![
            DVec2::new(30.0, 0.0),
            DVec2::new(10.0, 22.0),
            DVec2::new(-25.0, 12.0),
            DVec2::new(-20.0, -18.0),
            DVec2::new(8.0, -24.0),
        ],
        closed,
        start_tangent: None,
        end_tangent: None,
        shape: Default::default(),
    }
}

#[test]
fn the_fitted_offset_stays_within_tolerance_on_both_sides_and_folds_are_refused() {
    for closed in [true, false] {
        let source = FreeCurve::of(&blob(closed)).unwrap();
        for d in [3.0, -3.0] {
            let [a, b] = source.domain();
            let copy = FreeCurve::of(&source.offset(d, a, b).unwrap()).unwrap();
            let [c0, c1] = copy.domain();
            for t in copy.samples(c0, c1, 7) {
                let p = copy.point(t);
                let foot = source.project(p);
                let got = source.point(foot).distance(p);
                assert!((got - 3.0).abs() < 3.0 * TOLERANCE, "{closed} {d}: {got}");
            }
        }
        let [a, b] = source.domain();
        let inward = 200.0 * turning_area(&source).signum();
        assert_eq!(source.offset(inward, a, b).err(), Some("err_offset_fold"));
    }
}
