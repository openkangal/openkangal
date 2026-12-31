// SPDX-License-Identifier: AGPL-3.0-or-later
//! The thread size tables of the Hole's Threaded rows and of Thread/Tap
//! (docs/design/thread-table.md, docs/design/thread_tap.md).
//!
//! A thread is data only: nominal diameter, pitch, depth. A table row gives
//! the first two and the tap drill (the diameter of the hole before it is
//! tapped), so picking "M8" fills everything a Thread Definition needs.
//! Both tools read the same tables through this module; the tables
//! themselves are in `kangal-standard`, which the standard parts share.

mod fit;
mod own;

use crate::doc::{Thread, ThreadStandard};
pub use fit::{fitted, in_hole, name_of, of_hole, Misfit};
use kangal_standard::thread as series;
pub use kangal_standard::thread::{
    gauge, ThreadForm, ThreadSize, EXTERNAL_MINOR, INTERNAL_MINOR, METRIC_COARSE,
    METRIC_COARSE_NAMES, METRIC_FINE, METRIC_FINE_NAMES, PITCH_DIAMETER,
};
pub use own::{own_in, own_of, own_table, read_own, OWN_COLUMNS};

/// The table of a standard; none for `Custom`.
pub fn table(standard: ThreadStandard) -> &'static [ThreadSize] {
    match standard {
        ThreadStandard::Custom => &[],
        ThreadStandard::MetricCoarse => METRIC_COARSE,
        ThreadStandard::MetricFine => METRIC_FINE,
        ThreadStandard::UnifiedCoarse => series::UNIFIED_COARSE,
        ThreadStandard::UnifiedFine => series::UNIFIED_FINE,
        ThreadStandard::PipeParallel => series::PIPE_PARALLEL,
        ThreadStandard::PipeTaper => series::PIPE_TAPER,
    }
}

/// The designations of a standard's table, for a dialog Choice.
pub fn names(standard: ThreadStandard) -> &'static [&'static str] {
    match standard {
        ThreadStandard::Custom => &[],
        ThreadStandard::MetricCoarse => METRIC_COARSE_NAMES,
        ThreadStandard::MetricFine => METRIC_FINE_NAMES,
        ThreadStandard::UnifiedCoarse => series::UNIFIED_COARSE_NAMES,
        ThreadStandard::UnifiedFine => series::UNIFIED_FINE_NAMES,
        ThreadStandard::PipeParallel => series::PIPE_PARALLEL_NAMES,
        ThreadStandard::PipeTaper => series::PIPE_TAPER_NAMES,
    }
}

/// The row of a standard's table that matches the thread (its diameter and
/// pitch), if the thread was picked from one and not edited since.
pub fn row_of(thread: &Thread) -> Option<usize> {
    table(thread.standard).iter().position(|s| {
        (s.diameter - thread.diameter).abs() < 1e-9 && (s.pitch - thread.pitch).abs() < 1e-9
    })
}

/// The row of a standard's table whose Thread/Tap values are `diameter`
/// (minor for a thread, nominal for a tap: [`ThreadSize::thread_diameter`])
/// and `pitch`.
pub fn row_matching(
    standard: ThreadStandard,
    diameter: f64,
    pitch: f64,
    tap: bool,
) -> Option<usize> {
    table(standard).iter().position(|s| {
        (s.thread_diameter(tap) - diameter).abs() < 1e-9 && (s.pitch - pitch).abs() < 1e-9
    })
}

/// The rows of a standard's table that fit a support of diameter
/// `support` ([`ThreadSize::fits`]), as one range of rows: the tables are
/// sorted so that the sizes that fit are next to each other (a test checks
/// it), so the range is a slice of [`names`] a dialog can list. Empty when
/// none fits.
pub fn fitting(standard: ThreadStandard, support: f64, tap: bool) -> std::ops::Range<usize> {
    let rows = table(standard);
    let first = rows.iter().position(|s| s.fits(support, tap));
    let last = rows.iter().rposition(|s| s.fits(support, tap));
    match (first, last) {
        (Some(a), Some(b)) => a..b + 1,
        _ => 0..0,
    }
}

/// The row nearest in diameter to `diameter`.
pub fn nearest_row(standard: ThreadStandard, diameter: f64) -> usize {
    let mut best = (0, f64::INFINITY);
    for (i, s) in table(standard).iter().enumerate() {
        let d = (s.diameter - diameter).abs();
        if d < best.1 {
            best = (i, d);
        }
    }
    best.0
}

/// The Thread Diameter and pitch a thread with no standard starts with on a
/// support of diameter `support` (a hole when `tap`), so the thread fits it:
/// the metric coarse size for that support (for a hole the one whose tap drill
/// is nearest the hole, M2 x 0.4 in a 1.6 mm hole; for a shaft the one whose
/// diameter is nearest the shaft's), and when no size fits, that row's pitch
/// with the diameter the support asks for (a tap whose internal minor diameter
/// is the hole, a thread whose nominal diameter is the shaft). The Thread
/// Diameter is what Thread/Tap shows: nominal for a tap, minor for a thread on
/// a shaft.
pub fn custom_default(support: f64, tap: bool) -> (f64, f64) {
    let rows = METRIC_COARSE;
    let off = |s: &ThreadSize| {
        if tap {
            (s.tap_drill() - support).abs()
        } else {
            (s.diameter - support).abs()
        }
    };
    let best = fitting(ThreadStandard::MetricCoarse, support, tap)
        .min_by(|&a, &b| off(&rows[a]).total_cmp(&off(&rows[b])));
    if let Some(i) = best {
        return (rows[i].thread_diameter(tap), rows[i].pitch);
    }
    let pitch = rows[nearest_row(ThreadStandard::MetricCoarse, support)].pitch;
    if tap {
        (support + INTERNAL_MINOR * pitch, pitch)
    } else {
        (support - EXTERNAL_MINOR * pitch, pitch)
    }
}

/// Does a thread with no standard fit its support? `None` when it does, else
/// the note: a tap too large or too small for its hole, a thread too large or
/// too small for its shaft, with the support diameters that fit. The note only
/// says it; [`in_hole`] tells which taps cannot be cut at all.
pub fn custom_misfit(
    diameter: f64,
    pitch: f64,
    support: f64,
    tap: bool,
) -> Option<crate::body::Failure> {
    if !(diameter.is_finite() && pitch.is_finite() && diameter > 0.0 && pitch > 0.0) {
        return None;
    }
    let size = ThreadSize {
        name: "",
        diameter: if tap {
            diameter
        } else {
            diameter + EXTERNAL_MINOR * pitch
        },
        pitch,
        form: ThreadForm::Sixty,
    };
    misfit_note(&size, support, tap)
}

/// The note of a size that does not fit its support ([`ThreadSize::fits`]),
/// with the diameter of the support and those that fit.
fn misfit_note(size: &ThreadSize, support: f64, tap: bool) -> Option<crate::body::Failure> {
    if size.fits(support, tap) {
        return None;
    }
    let (lo, hi) = if tap {
        (size.minor_internal(), size.diameter)
    } else {
        (size.pitch_diameter(), size.diameter)
    };
    let key = match (tap, support < lo) {
        (true, true) => "note_thread_too_large_for_hole",
        (true, false) => "note_thread_too_small_for_hole",
        (false, true) => "note_thread_too_large_for_shaft",
        (false, false) => "note_thread_too_small_for_shaft",
    };
    Some(crate::body::Failure {
        key,
        detail: Some(crate::body::Detail::raw(format!(
            "{} mm; {}–{} mm",
            fit::mm(support),
            fit::mm(lo),
            fit::mm(hi)
        ))),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The sizes that fit one support are next to each other in every
    /// table, so `fitting` can hand a dialog a slice of the names: both
    /// ends of the fit interval rise with the row.
    #[test]
    fn the_sizes_that_fit_a_support_are_next_to_each_other() {
        for standard in [ThreadStandard::MetricCoarse, ThreadStandard::MetricFine] {
            let rows = table(standard);
            for w in rows.windows(2) {
                assert!(
                    w[0].minor_external() < w[1].minor_external(),
                    "{}",
                    w[1].name
                );
                assert!(
                    w[0].minor_internal() < w[1].minor_internal(),
                    "{}",
                    w[1].name
                );
                assert!(w[0].diameter <= w[1].diameter);
            }
            for tap in [false, true] {
                let mut d = 1.0;
                while d < 70.0 {
                    let range = fitting(standard, d, tap);
                    for (i, s) in rows.iter().enumerate() {
                        assert_eq!(range.contains(&i), s.fits(d, tap), "{} at {d}", s.name);
                    }
                    d += 0.05;
                }
            }
        }
    }

    #[test]
    fn shafts_and_holes_list_the_sizes_they_carry() {
        let coarse = |d: f64, tap: bool| {
            fitting(ThreadStandard::MetricCoarse, d, tap)
                .map(|i| METRIC_COARSE_NAMES[i])
                .collect::<Vec<_>>()
        };
        // A 10 mm shaft carries M10; the M10 tap drill (8.5) takes an M10 tap.
        assert_eq!(coarse(10.0, false), ["M10"]);
        assert_eq!(coarse(8.5, true), ["M10"]);
        assert_eq!(coarse(5.0, true), ["M6"]);
        // A 6 mm hole takes no tap: it is the nominal diameter of M6.
        assert!(coarse(6.0, true).is_empty());
        let fine: Vec<_> = fitting(ThreadStandard::MetricFine, 10.0, false)
            .map(|i| METRIC_FINE_NAMES[i])
            .collect();
        assert_eq!(fine, ["M10x1.25", "M10x1"]);
        assert_eq!(
            row_matching(ThreadStandard::MetricCoarse, 10.0, 1.5, true),
            Some(9)
        );
        assert_eq!(
            row_matching(ThreadStandard::MetricCoarse, 10.0, 1.5, false),
            None
        );
    }

    /// A thread with no standard starts fitting its support, and a typed one
    /// that does not fit says so.
    #[test]
    fn a_custom_thread_starts_from_its_support_and_a_misfit_is_noted() {
        let close = |a: (f64, f64), b: (f64, f64)| {
            assert!(
                (a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9,
                "{a:?} {b:?}"
            )
        };
        // The tap drill of M2 is 1.6; of M10, 8.5.
        close(custom_default(1.6, true), (2.0, 0.4));
        close(custom_default(8.5, true), (10.0, 1.5));
        // A 10 mm shaft: M10, Thread Diameter its minor diameter.
        close(
            custom_default(10.0, false),
            (METRIC_COARSE[9].minor_external(), 1.5),
        );
        // No coarse tap fits a 6 mm hole: the M6 pitch, sized to the hole.
        let (d, p) = custom_default(6.0, true);
        assert_eq!(p, 1.0);
        assert!(custom_misfit(d, p, 6.0, true).is_none());
        for (support, tap) in [
            (1.6, true),
            (8.5, true),
            (6.0, true),
            (10.0, false),
            (3.3, false),
        ] {
            let (d, p) = custom_default(support, tap);
            assert!(
                custom_misfit(d, p, support, tap).is_none(),
                "{support} {tap}"
            );
        }
        // A 10 mm tap in a 1.6 mm hole.
        let note = custom_misfit(10.0, 1.5, 1.6, true).unwrap();
        assert_eq!(note.key, "note_thread_too_large_for_hole");
        assert_eq!(
            note.detail.unwrap().text(crate::i18n::Lang::En),
            "1.6 mm; 8.376–10 mm"
        );
        // The Hole's old start: a 12 mm tap in an 8.5 mm hole.
        assert!(custom_misfit(12.0, 1.75, 8.5, true).is_some());
        assert_eq!(
            custom_misfit(8.0, 1.25, 8.5, true).unwrap().key,
            "note_thread_too_small_for_hole"
        );
        // A thread whose nominal diameter is above the shaft, and one far
        // below it.
        assert_eq!(
            custom_misfit(10.0, 1.5, 10.0, false).unwrap().key,
            "note_thread_too_large_for_shaft"
        );
        assert_eq!(
            custom_misfit(4.0, 0.7, 10.0, false).unwrap().key,
            "note_thread_too_small_for_shaft"
        );
    }
}
