// SPDX-License-Identifier: AGPL-3.0-or-later
//! The pipe thread with a taper of 1 in 16 (R outside, Rc inside; ISO 7-1):
//! the sizes and pitches of the parallel one, whose diameters it has at its
//! gauge plane, and how far that plane is from the thin end of the outer
//! thread. The gauge lengths were taken from an open page and are to be
//! compared with the standard.

use super::{ThreadForm, ThreadSize};

const fn taper(name: &'static str, diameter: f64, per_inch: f64) -> ThreadSize {
    ThreadSize {
        name,
        diameter,
        pitch: 25.4 / per_inch,
        form: ThreadForm::FiftyFive,
    }
}

/// The taper pipe thread, 1/16 to 2.
pub const PIPE_TAPER: &[ThreadSize] = &[
    taper("R1/16", 7.723, 28.0),
    taper("R1/8", 9.728, 28.0),
    taper("R1/4", 13.157, 19.0),
    taper("R3/8", 16.662, 19.0),
    taper("R1/2", 20.955, 14.0),
    taper("R3/4", 26.441, 14.0),
    taper("R1", 33.249, 11.0),
    taper("R1 1/4", 41.91, 11.0),
    taper("R1 1/2", 47.803, 11.0),
    taper("R2", 59.614, 11.0),
];

/// The designations of `PIPE_TAPER`, for a dialog Choice (index = row).
pub const PIPE_TAPER_NAMES: &[&str] = &[
    "R1/16", "R1/8", "R1/4", "R3/8", "R1/2", "R3/4", "R1", "R1 1/4", "R1 1/2", "R2",
];

/// From the thin end of the outer thread to its gauge plane (mm), row by row.
const GAUGE: [f64; 10] = [4.0, 4.0, 6.0, 6.4, 8.2, 9.5, 10.4, 12.7, 12.7, 15.9];

/// How much the diameter grows on a length of 1.
const TAPER: f64 = 1.0 / 16.0;

/// The gauge length of the size `name` and the major diameter at the thin end
/// of its outer thread.
pub fn gauge(name: &str) -> Option<[f64; 2]> {
    let row = PIPE_TAPER.iter().position(|s| s.name == name)?;
    Some([GAUGE[row], PIPE_TAPER[row].diameter - GAUGE[row] * TAPER])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_half_inch_thread_is_smaller_at_its_end() {
        let names = PIPE_TAPER.iter().map(|r| r.name);
        assert!(names.eq(PIPE_TAPER_NAMES.iter().copied()));
        let [length, end] = gauge("R1/2").unwrap();
        assert_eq!(length, 8.2);
        assert!((end - 20.4425).abs() < 1e-9);
        // The minor diameter there: 0.640327 P deep on each side.
        let half = PIPE_TAPER[4];
        let pitch = 25.4 / 14.0;
        assert!((half.pitch - pitch).abs() < 1e-12);
        assert!((half.minor_internal() - 18.631526).abs() < 2e-3);
        assert!((end - 2.0 * 0.640327 * pitch - 18.119026).abs() < 1e-5);
        assert_eq!(gauge("R5"), None);
    }

    /// Where the parallel thread has the same size, it has the same diameter.
    #[test]
    fn the_sizes_are_those_of_the_parallel_thread() {
        for row in PIPE_TAPER {
            let name = row.name.replacen('R', "G", 1);
            let other = super::super::PIPE_PARALLEL.iter().find(|r| r.name == name);
            assert_eq!(
                other.map(|r| (r.diameter, r.pitch)),
                Some((row.diameter, row.pitch))
            );
        }
    }
}
