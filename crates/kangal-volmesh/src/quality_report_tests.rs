// SPDX-License-Identifier: AGPL-3.0-or-later
//! Unit tests of `quality_report` and `quality_limits`: meshes with planted
//! bad elements.

use super::*;
use crate::test_meshes::{add_tet, cube, shift_diagonal, sliver, CORNER};

fn report(mesh: &Mesh, worst: usize) -> QualityReport {
    quality_report(mesh, &QualityLimits::default(), worst).unwrap()
}

/// Slivers of height `h` beside a cube of 1296 elements.
fn with_slivers(count: usize, h: f64) -> Mesh {
    let mut mesh = cube(6);
    for i in 0..count {
        let at = DVec3::new(3.0 * i as f64, 0.0, 20.0);
        add_tet(&mut mesh, sliver(h).map(|p| p + at));
    }
    mesh
}

#[test]
fn a_clean_mesh_is_good() {
    let r = report(&cube(3), 5);
    assert_eq!(r.elements, 162);
    assert_eq!(r.verdict.rating, Rating::Good);
    assert_eq!(r.verdict.measure, None);
    assert_eq!((r.warnings.count, r.errors.count), (0, 0));
    // Linear elements have no scaled Jacobian and no middle nodes.
    assert!(r.measure(Measure::ScaledJacobian).is_none());
    assert!(r.measure(Measure::MiddleOffset).is_none());
    assert_eq!(r.measures.len(), 10);
    let angles = r.measure(Measure::MinDihedral).unwrap();
    assert!((angles.min - 45.0).abs() < 1e-9 && (angles.mean - 45.0).abs() < 1e-9);
    assert_eq!(r.worst.len(), 5);
    assert!(r.worst.iter().all(|w| w.grade == Grade::Good));
}

#[test]
fn planted_folds_are_found_with_place_and_face() {
    let n = 6;
    let mut mesh = cube(n).to_tet10();
    let folded = shift_diagonal(&mut mesh, n, [2, 3, 1], 0.3);
    let poor = shift_diagonal(&mut mesh, n, [4, 1, 3], 0.21);
    let r = report(&mesh, 14);

    let j = r.measure(Measure::ScaledJacobian).unwrap();
    assert!((j.min + 0.2).abs() < 1e-9, "{}", j.min);
    assert_eq!((j.warnings.count, j.errors.count), (12, 6));
    assert!((j.errors.share - 6.0 / 1296.0).abs() < 1e-15);
    // 6 under zero, 6 at 0.16, the rest straight.
    assert_eq!(j.histogram.below, 6);
    assert_eq!(j.histogram.counts[3], 6);
    assert_eq!(j.histogram.counts[19], 1284);
    assert_eq!(j.histogram.above, 0);

    assert_eq!(r.verdict.rating, Rating::NotUsable);
    assert_eq!(r.verdict.measure, Some(Measure::ScaledJacobian));
    assert!(r
        .verdict
        .reason
        .starts_with("6 of 1296 elements (0.46 %) have a scaled Jacobian of 0.02 or less"));

    let mut found: Vec<usize> = r.worst[..6].iter().map(|w| w.element).collect();
    found.sort_unstable();
    assert_eq!(found, (folded..folded + 6).collect::<Vec<_>>());
    let mut found: Vec<usize> = r.worst[6..12].iter().map(|w| w.element).collect();
    found.sort_unstable();
    assert_eq!(found, (poor..poor + 6).collect::<Vec<_>>());
    assert_eq!(r.worst[13].grade, Grade::Good);

    for w in &r.worst[..6] {
        assert_eq!(
            (w.grade, w.measure),
            (Grade::Error, Measure::ScaledJacobian)
        );
        assert!((w.value + 0.2).abs() < 1e-9);
        assert!((w.size - 3f64.sqrt()).abs() < 1e-12);
        for (x, cell) in w.place.iter().zip([2.0, 3.0, 1.0]) {
            assert!((cell..=cell + 1.0).contains(x));
        }
        // One cell above the bottom, two and more from every other face.
        let near = w.near.as_ref().unwrap();
        assert_eq!(near.name, "z0");
        assert!((near.distance - w.place[2]).abs() < 1e-12);
        assert!(!near.touches);
    }
}

#[test]
fn an_element_on_a_face_touches_it() {
    let mesh = cube(6);
    let q = element_quality(&mesh).unwrap();
    let all = worst_elements(&mesh, &q, &QualityLimits::default(), None, q.len()).unwrap();
    assert_eq!(all.len(), q.len());
    for w in all {
        let near = w.near.unwrap();
        // The nearest side of the cube.
        let d = w.place.iter().map(|x| x.min(6.0 - x)).fold(6.0, f64::min);
        assert!((near.distance - d).abs() < 1e-12);
        let on = mesh.side_sets[&near.name]
            .iter()
            .any(|s| s.0 as usize == w.element);
        assert_eq!(near.touches, on);
    }
}

#[test]
fn the_verdict_follows_the_shares() {
    // Smallest angle 1.1°, beyond its error limit but with sound equations.
    let r = report(&with_slivers(1, 0.01), 1);
    assert_eq!(r.verdict.rating, Rating::WithCare);
    assert_eq!(r.verdict.measure, Some(Measure::MinDihedral));
    assert!(r
        .verdict
        .reason
        .starts_with("1 of 1297 elements (0.077 %) has a"));
    assert_eq!(r.worst[0].element, 1296);
    // 14 of 1310 are more than one in a hundred.
    let r = report(&with_slivers(14, 0.01), 1);
    assert_eq!(r.errors.count, 14);
    assert_eq!(r.verdict.rating, Rating::NotUsable);

    // 9.1°: a warning. 60 of 1356 pass, 70 of 1366 are over 5 %.
    let r = report(&with_slivers(60, 0.08), 1);
    assert_eq!((r.warnings.count, r.errors.count), (60, 0));
    assert_eq!(r.verdict.rating, Rating::Good);
    let r = report(&with_slivers(70, 0.08), 1);
    assert_eq!(r.verdict.rating, Rating::WithCare);
}

#[test]
fn one_inverted_or_flat_element_spoils_the_mesh() {
    let [a, b, c, d] = CORNER;
    for bad in [[a, c, b, d], sliver(0.0)] {
        let mut mesh = with_slivers(1, 0.01);
        let e = add_tet(&mut mesh, bad.map(|p| p - DVec3::splat(9.0)));
        let r = report(&mesh, 2);
        assert_eq!(r.verdict.rating, Rating::NotUsable);
        assert_eq!(r.verdict.measure, Some(Measure::Volume));
        assert!(r.verdict.reason.contains("a volume of 0 mm³ or less"));
        // Before the sliver, although that has more bad measures.
        assert_eq!(
            (r.worst[0].element, r.worst[0].measure),
            (e, Measure::Volume)
        );
        assert_eq!(r.worst[1].element, 1296);
    }
}

#[test]
fn histograms_count_every_element_once() {
    let mut mesh = with_slivers(5, 0.01);
    add_tet(&mut mesh, sliver(0.0));
    for r in &report(&mesh, 0).measures {
        let h = &r.histogram;
        assert_eq!(h.edges.len(), h.counts.len() + 1);
        assert!(h.edges.windows(2).all(|w| w[0] < w[1]));
        let sum = h.counts.iter().sum::<usize>() + h.below + h.above;
        assert_eq!(sum, 1302, "{:?}", r.measure);
        assert_eq!(h.fraction(f64::NEG_INFINITY), 0.0);
        assert_eq!(h.fraction(f64::INFINITY), 1.0);
    }
    // Volumes 0.0033 to 1/6 fill the scale from end to end.
    let r = report(&mesh, 0);
    let v = &r.measure(Measure::Volume).unwrap().histogram;
    assert_eq!((v.below, v.counts[0], v.counts[19]), (1, 5, 1296));
}

#[test]
fn worst_by_one_measure() {
    let mut mesh = cube(2);
    let long = add_tet(
        &mut mesh,
        CORNER.map(|p| p * DVec3::new(1.0, 1.0, 5.0) + DVec3::splat(9.0)),
    );
    let flat = add_tet(&mut mesh, sliver(0.02).map(|p| p - DVec3::splat(9.0)));
    let q = element_quality(&mesh).unwrap();
    let limits = QualityLimits::default();
    let worst = |m| worst_elements(&mesh, &q, &limits, Some(m), 1).unwrap()[0].element;
    assert_eq!(worst(Measure::EdgeRatio), long);
    assert_eq!(worst(Measure::MaxDihedral), flat);
    assert_eq!(worst(Measure::Volume), flat);
    let none = worst_elements(&mesh, &q, &limits, Some(Measure::ScaledJacobian), 3).unwrap();
    assert!(none.is_empty());

    let marks = elements_graded(&q, &limits, None, Grade::Warning);
    let marked: Vec<usize> = (0..marks.len()).filter(|&e| marks[e]).collect();
    assert_eq!(marked, [flat]);
}

#[test]
fn limits_can_be_changed_and_are_checked() {
    let mesh = cube(2);
    let mut limits = QualityLimits::default();
    limits
        .set(Measure::MinDihedral, Some(50.0), Some(30.0))
        .unwrap();
    let r = quality_report(&mesh, &limits, 0).unwrap();
    assert_eq!(r.warnings.count, 48);
    assert_eq!(r.verdict.rating, Rating::WithCare);

    for (m, w, e) in [
        (Measure::MinDihedral, 5.0, 10.0),
        (Measure::MaxDihedral, 175.0, 170.0),
        (Measure::Shape, f64::NAN, 0.1),
    ] {
        assert!(matches!(
            limits.set(m, Some(w), Some(e)),
            Err(QualityError::BadLimits(_))
        ));
    }
    limits.error_share = 1.5;
    assert!(matches!(
        quality_report(&mesh, &limits, 0),
        Err(QualityError::BadLimits(_))
    ));
    let wrong = report_of(&mesh, &[], &QualityLimits::default(), 0);
    assert_eq!(
        wrong,
        Err(QualityError::WrongLength {
            expected: 48,
            got: 0
        })
    );
}

#[test]
fn a_measure_that_is_told_counts_once_it_has_a_limit() {
    // 5 of 1301 are flat: far beyond the usual range of the condition number.
    let mesh = with_slivers(5, 0.08);
    let limits = QualityLimits::default();
    let r = quality_report(&mesh, &limits, 1).unwrap();
    assert_eq!(r.measure(Measure::Condition).unwrap().warnings.count, 5);
    assert_eq!((r.verdict.measure, r.errors.count), (None, 0));
    assert_ne!(r.worst[0].measure, Measure::Condition);
    let mut own = limits.clone();
    own.set(Measure::Condition, Some(3.0), Some(5.0)).unwrap();
    // 5.94 each.
    let r = quality_report(&mesh, &own, 1).unwrap();
    assert_eq!(r.errors.count, 5);
    assert_eq!(r.verdict.measure, Some(Measure::Condition));
    assert_eq!(
        own.get(Measure::Condition).reason,
        limits.get(Measure::Condition).reason
    );
}

#[test]
fn shares_are_written_short() {
    for (p, want) in [
        (0.0, "0"),
        (0.4629, "0.46"),
        (0.0771, "0.077"),
        (5.0, "5"),
        (5.12, "5.1"),
        (100.0, "100"),
    ] {
        assert_eq!(rounded(p), want);
    }
}
