// SPDX-License-Identifier: AGPL-3.0-or-later
//! The inch thread series beside the metric ones of [`super::metric`]:
//! Unified coarse and fine (ASME B1.1, 60 degrees) and the parallel pipe
//! thread G (ISO 228-1, 55 degrees). Diameters in mm, pitches from threads
//! per inch (docs/design/part-options.md section 3).

use super::{ThreadForm, ThreadSize};

const INCH: f64 = 25.4;

const fn unified(name: &'static str, diameter: f64, per_inch: f64) -> ThreadSize {
    ThreadSize {
        name,
        diameter,
        pitch: INCH / per_inch,
        form: ThreadForm::Sixty,
    }
}

const fn pipe(name: &'static str, diameter: f64, per_inch: f64) -> ThreadSize {
    ThreadSize {
        name,
        diameter,
        pitch: INCH / per_inch,
        form: ThreadForm::FiftyFive,
    }
}

/// The Unified coarse series (UNC), No. 1 to 2 inches.
pub const UNIFIED_COARSE: &[ThreadSize] = &[
    unified("No.1-64", 1.8542, 64.0),
    unified("No.2-56", 2.1844, 56.0),
    unified("No.3-48", 2.5146, 48.0),
    unified("No.4-40", 2.8448, 40.0),
    unified("No.5-40", 3.175, 40.0),
    unified("No.6-32", 3.5052, 32.0),
    unified("No.8-32", 4.1656, 32.0),
    unified("No.10-24", 4.826, 24.0),
    unified("No.12-24", 5.4864, 24.0),
    unified("1/4-20", 6.35, 20.0),
    unified("5/16-18", 7.9375, 18.0),
    unified("3/8-16", 9.525, 16.0),
    unified("7/16-14", 11.1125, 14.0),
    unified("1/2-13", 12.7, 13.0),
    unified("9/16-12", 14.2875, 12.0),
    unified("5/8-11", 15.875, 11.0),
    unified("3/4-10", 19.05, 10.0),
    unified("7/8-9", 22.225, 9.0),
    unified("1-8", 25.4, 8.0),
    unified("1 1/8-7", 28.575, 7.0),
    unified("1 1/4-7", 31.75, 7.0),
    unified("1 3/8-6", 34.925, 6.0),
    unified("1 1/2-6", 38.1, 6.0),
    unified("1 3/4-5", 44.45, 5.0),
    unified("2-4.5", 50.8, 4.5),
];

/// The designations of `UNIFIED_COARSE`, for a dialog Choice (index = row).
pub const UNIFIED_COARSE_NAMES: &[&str] = &[
    "No.1-64", "No.2-56", "No.3-48", "No.4-40", "No.5-40", "No.6-32", "No.8-32", "No.10-24",
    "No.12-24", "1/4-20", "5/16-18", "3/8-16", "7/16-14", "1/2-13", "9/16-12", "5/8-11", "3/4-10",
    "7/8-9", "1-8", "1 1/8-7", "1 1/4-7", "1 3/8-6", "1 1/2-6", "1 3/4-5", "2-4.5",
];

/// The Unified fine series (UNF), No. 0 to 1 1/2 inches.
pub const UNIFIED_FINE: &[ThreadSize] = &[
    unified("No.0-80", 1.524, 80.0),
    unified("No.1-72", 1.8542, 72.0),
    unified("No.2-64", 2.1844, 64.0),
    unified("No.3-56", 2.5146, 56.0),
    unified("No.4-48", 2.8448, 48.0),
    unified("No.5-44", 3.175, 44.0),
    unified("No.6-40", 3.5052, 40.0),
    unified("No.8-36", 4.1656, 36.0),
    unified("No.10-32", 4.826, 32.0),
    unified("No.12-28", 5.4864, 28.0),
    unified("1/4-28", 6.35, 28.0),
    unified("5/16-24", 7.9375, 24.0),
    unified("3/8-24", 9.525, 24.0),
    unified("7/16-20", 11.1125, 20.0),
    unified("1/2-20", 12.7, 20.0),
    unified("9/16-18", 14.2875, 18.0),
    unified("5/8-18", 15.875, 18.0),
    unified("3/4-16", 19.05, 16.0),
    unified("7/8-14", 22.225, 14.0),
    unified("1-12", 25.4, 12.0),
    unified("1 1/8-12", 28.575, 12.0),
    unified("1 1/4-12", 31.75, 12.0),
    unified("1 3/8-12", 34.925, 12.0),
    unified("1 1/2-12", 38.1, 12.0),
];

/// The designations of `UNIFIED_FINE`, for a dialog Choice (index = row).
pub const UNIFIED_FINE_NAMES: &[&str] = &[
    "No.0-80", "No.1-72", "No.2-64", "No.3-56", "No.4-48", "No.5-44", "No.6-40", "No.8-36",
    "No.10-32", "No.12-28", "1/4-28", "5/16-24", "3/8-24", "7/16-20", "1/2-20", "9/16-18",
    "5/8-18", "3/4-16", "7/8-14", "1-12", "1 1/8-12", "1 1/4-12", "1 3/8-12", "1 1/2-12",
];

/// The parallel pipe thread G, 1/16 to 4: the size is the pipe's, the
/// diameter the thread's.
pub const PIPE_PARALLEL: &[ThreadSize] = &[
    pipe("G1/16", 7.723, 28.0),
    pipe("G1/8", 9.728, 28.0),
    pipe("G1/4", 13.157, 19.0),
    pipe("G3/8", 16.662, 19.0),
    pipe("G1/2", 20.955, 14.0),
    pipe("G5/8", 22.911, 14.0),
    pipe("G3/4", 26.441, 14.0),
    pipe("G7/8", 30.201, 14.0),
    pipe("G1", 33.249, 11.0),
    pipe("G1 1/8", 37.897, 11.0),
    pipe("G1 1/4", 41.91, 11.0),
    pipe("G1 1/2", 47.803, 11.0),
    pipe("G1 3/4", 53.746, 11.0),
    pipe("G2", 59.614, 11.0),
    pipe("G2 1/4", 65.71, 11.0),
    pipe("G2 1/2", 75.184, 11.0),
    pipe("G2 3/4", 81.534, 11.0),
    pipe("G3", 87.884, 11.0),
    pipe("G3 1/2", 100.33, 11.0),
    pipe("G4", 113.03, 11.0),
];

/// The designations of `PIPE_PARALLEL`, for a dialog Choice (index = row).
pub const PIPE_PARALLEL_NAMES: &[&str] = &[
    "G1/16", "G1/8", "G1/4", "G3/8", "G1/2", "G5/8", "G3/4", "G7/8", "G1", "G1 1/8", "G1 1/4",
    "G1 1/2", "G1 3/4", "G2", "G2 1/4", "G2 1/2", "G2 3/4", "G3", "G3 1/2", "G4",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_name_is_its_row_and_the_rows_grow() {
        for (rows, names) in [
            (UNIFIED_COARSE, UNIFIED_COARSE_NAMES),
            (UNIFIED_FINE, UNIFIED_FINE_NAMES),
            (PIPE_PARALLEL, PIPE_PARALLEL_NAMES),
        ] {
            assert!(rows.iter().map(|r| r.name).eq(names.iter().copied()));
            assert!(rows.windows(2).all(|w| w[0].diameter < w[1].diameter));
        }
    }

    #[test]
    fn known_sizes_have_their_published_minor_diameters() {
        // G1/2: major 20.955, minor 18.631 (ISO 228-1).
        let half = PIPE_PARALLEL.iter().find(|r| r.name == "G1/2").unwrap();
        assert!((half.minor_internal() - 18.631).abs() < 2e-3);
        // 1/4-20 UNC: the internal minor diameter is 0.1959 in.
        let quarter = UNIFIED_COARSE.iter().find(|r| r.name == "1/4-20").unwrap();
        assert!((quarter.minor_internal() / INCH - 0.1959).abs() < 1e-4);
        assert!((quarter.tap_drill() - 5.08).abs() < 1e-9);
    }
}
