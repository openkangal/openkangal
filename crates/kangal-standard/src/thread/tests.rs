// SPDX-License-Identifier: AGPL-3.0-or-later
//! The thread tables agree with themselves and with well-known sizes.

use super::*;

#[test]
fn the_names_match_the_rows() {
    assert_eq!(METRIC_COARSE.len(), METRIC_COARSE_NAMES.len());
    for (s, n) in METRIC_COARSE.iter().zip(METRIC_COARSE_NAMES) {
        assert_eq!(s.name, *n);
    }
}

#[test]
fn well_known_sizes_have_their_coarse_pitch_and_tap_drill() {
    let find = |n: &str| METRIC_COARSE.iter().find(|s| s.name == n).unwrap();
    assert_eq!(find("M8").pitch, 1.25);
    assert!((find("M8").tap_drill() - 6.75).abs() < 1e-9);
    assert_eq!(find("M16").pitch, 2.0);
    assert!((find("M16").tap_drill() - 14.0).abs() < 1e-9);
    assert!((find("M10").tap_drill() - 8.5).abs() < 1e-9);
}

#[test]
fn the_fine_names_match_the_rows_and_the_fine_pitches_are_finer() {
    assert_eq!(METRIC_FINE.len(), METRIC_FINE_NAMES.len());
    for (s, n) in METRIC_FINE.iter().zip(METRIC_FINE_NAMES) {
        assert_eq!(s.name, *n);
        let coarse = METRIC_COARSE
            .iter()
            .find(|c| c.diameter == s.diameter)
            .unwrap();
        assert!(s.pitch < coarse.pitch, "{}", s.name);
    }
    for w in METRIC_FINE.windows(2) {
        assert!(
            w[0].diameter < w[1].diameter
                || (w[0].diameter == w[1].diameter && w[0].pitch > w[1].pitch)
        );
    }
}

#[test]
fn iso_minor_diameters_of_well_known_sizes() {
    let m10 = METRIC_COARSE.iter().find(|s| s.name == "M10").unwrap();
    assert!((m10.minor_external() - 8.160).abs() < 1e-3);
    assert!((m10.minor_internal() - 8.376).abs() < 1e-3);
    assert!((m10.thread_diameter(true) - 10.0).abs() < 1e-12);
    assert!((m10.thread_diameter(false) - m10.minor_external()).abs() < 1e-12);
}

#[test]
fn diameters_rise_and_every_tap_drill_is_positive() {
    for w in METRIC_COARSE.windows(2) {
        assert!(w[0].diameter < w[1].diameter);
        assert!(w[0].pitch <= w[1].pitch);
    }
    assert!(METRIC_COARSE.iter().all(|s| s.tap_drill() > 0.0));
}
