// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;
use kangal_analysis::{Histogram, QualityLimits};

fn of(counts: Vec<usize>, below: usize, above: usize) -> MeasureReport {
    let edges = (0..=counts.len()).map(|i| 5.0 * i as f64).collect();
    MeasureReport {
        measure: Measure::MinDihedral,
        limit: *QualityLimits::default().get(Measure::MinDihedral),
        min: 0.0,
        max: 1.0,
        mean: 0.5,
        warnings: Default::default(),
        errors: Default::default(),
        histogram: Histogram {
            edges,
            counts,
            below,
            above,
        },
    }
}

#[test]
fn a_histogram_runs_from_the_first_step_with_elements_to_the_last() {
    let f = NumberFormat::default();
    let rows = histogram(&of(vec![0, 1, 0, 32, 0, 0], 0, 0), &f);
    assert_eq!(rows.len(), 3, "{rows:?}");
    assert!(
        rows[0].starts_with("5° ... 10°: 1 (3.0 %) \u{2014}"),
        "{rows:?}"
    );
    // An empty step between two that are not stays: the gap is seen.
    assert!(rows[1].contains(": 0 (0.0 %)"), "{rows:?}");
    let bar = |r: &str| r.matches('\u{2014}').count();
    assert_eq!([bar(&rows[0]), bar(&rows[1]), bar(&rows[2])], [1, 0, 16]);
}

#[test]
fn elements_outside_the_steps_are_counted_too() {
    let rows = histogram(&of(vec![4, 0], 2, 2), &NumberFormat::default());
    assert_eq!(rows.len(), 4);
    assert!(rows[0].starts_with("< 0°: 2 (25.0 %)"), "{rows:?}");
    assert!(rows[3].starts_with("> 10°: 2 (25.0 %)"), "{rows:?}");
}

#[test]
fn faces_told_by_number_get_their_names() {
    let name = |f: usize| (f == 3).then(|| "Pad.1".to_owned());
    let told = named_faces("face 3, beside face 4: 3 of them", name);
    assert_eq!(told, "Pad.1, beside face 4: 3 of them");
}
