// SPDX-License-Identifier: AGPL-3.0-or-later
//! Whether a thread can be cut in its hole, and which thread a hole takes
//! that starts with the one of another hole (docs/design/thread-table.md,
//! "A thread belongs to its hole").

use super::{misfit_note, table};
use crate::body::{Detail, Failure};
use crate::doc::{Hole, Thread, ThreadStandard};
use kangal_standard::thread::{ThreadForm, ThreadSize, FIT_TOLERANCE};

/// How far from its tap drill, in pitches, a hole still counts as drilled
/// for a size: the drills on sale differ from it by less (M8: 6.8 for 6.75).
const DRILL_ROUNDING: f64 = 0.1;

/// How much smaller than the crest of the thread, in pitches, a hole may be
/// for the lead of the tap, thinner than its core, still to find its way in.
const TAP_LEAD: f64 = 0.25;

/// What is wrong with a thread in its hole.
#[derive(Clone, Debug, PartialEq)]
pub struct Misfit {
    /// The message, with the diameter of the hole and the tap drill.
    pub why: Failure,
    /// It cannot be cut there; else it can, but not as it should be.
    pub refused: bool,
}

/// The size with the values of a thread; none while a value is no number
/// above zero (a message of its own).
fn size_of(diameter: f64, pitch: f64, standard: ThreadStandard) -> Option<ThreadSize> {
    let typed = |v: f64| v.is_finite() && v > 0.0;
    (typed(diameter) && typed(pitch)).then_some(ThreadSize {
        name: "",
        diameter,
        pitch,
        form: match standard {
            ThreadStandard::PipeParallel | ThreadStandard::PipeTaper => ThreadForm::FiftyFive,
            _ => ThreadForm::Sixty,
        },
    })
}

/// A length as the messages say it.
pub(super) fn mm(v: f64) -> String {
    let s = format!("{v:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// Checks the thread `diameter` x `pitch` in a hole of diameter `hole`. It
/// is refused where there is nothing to cut (the hole is not smaller than the
/// thread) and where the tap does not go in ([`TAP_LEAD`]). Between those a
/// hole that is a little tight, or that leaves the thread less than 60 % of
/// its depth, is noted.
pub fn in_hole(diameter: f64, pitch: f64, standard: ThreadStandard, hole: f64) -> Option<Misfit> {
    let size = size_of(diameter, pitch, standard)?;
    if !(hole.is_finite() && hole > 0.0) {
        return None;
    }
    let with_drill = |key: &'static str| Failure {
        key,
        detail: Some(Detail::raw(format!(
            "hole {} mm, tap drill {} mm",
            mm(hole),
            mm(size.tap_drill())
        ))),
    };
    let lead = size.minor_internal() - TAP_LEAD * pitch;
    let refused = |key| {
        Some(Misfit {
            why: with_drill(key),
            refused: true,
        })
    };
    if hole >= diameter - FIT_TOLERANCE {
        return refused("err_thread_hole_too_wide");
    }
    if hole < lead - FIT_TOLERANCE {
        return refused("err_thread_hole_too_narrow");
    }
    let shallow = || {
        (hole > size.pitch_diameter() + FIT_TOLERANCE)
            .then(|| with_drill("note_thread_shallow_in_hole"))
    };
    let why = misfit_note(&size, hole, true).or_else(shallow)?;
    Some(Misfit {
        why,
        refused: false,
    })
}

/// What is wrong with the thread of `hole`; none of a hole without one.
pub fn of_hole(hole: &Hole) -> Option<Misfit> {
    let t = &hole.thread;
    if !t.threaded {
        return None;
    }
    in_hole(t.diameter, t.pitch, t.standard, hole.diameter)
}

/// The thread a hole of diameter `hole` takes when it starts with `kept`,
/// the thread of another hole: the same one where it can be cut well, else
/// the size of the same standard (metric coarse for typed values) whose tap
/// drill this hole is. None: the hole is no tap drill of that standard.
pub fn fitted(kept: &Thread, hole: f64) -> Option<Thread> {
    if in_hole(kept.diameter, kept.pitch, kept.standard, hole).is_none() {
        return Some(*kept);
    }
    let rows = match kept.standard {
        ThreadStandard::Custom => table(ThreadStandard::MetricCoarse),
        standard => table(standard),
    };
    let off = |s: &ThreadSize| (s.tap_drill() - hole).abs();
    let size = rows
        .iter()
        .filter(|s| off(s) <= DRILL_ROUNDING * s.pitch + FIT_TOLERANCE)
        .min_by(|a, b| off(a).total_cmp(&off(b)))?;
    Some(Thread {
        diameter: size.diameter,
        pitch: size.pitch,
        ..*kept
    })
}

/// The name of a thread for a message: its size, else its values.
pub fn name_of(thread: &Thread) -> String {
    match super::row_of(thread) {
        Some(i) => table(thread.standard)[i].name.to_owned(),
        None => format!("{} x {}", mm(thread.diameter), mm(thread.pitch)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::thread::METRIC_COARSE;

    fn metric(name: &str) -> Thread {
        let size = METRIC_COARSE.iter().find(|s| s.name == name).unwrap();
        Thread {
            threaded: true,
            diameter: size.diameter,
            pitch: size.pitch,
            standard: ThreadStandard::MetricCoarse,
            ..Thread::default()
        }
    }

    fn check(name: &str, hole: f64) -> Option<(bool, &'static str)> {
        let t = metric(name);
        in_hole(t.diameter, t.pitch, t.standard, hole).map(|m| (m.refused, m.why.key))
    }

    #[test]
    fn every_size_fits_its_own_tap_drill() {
        for standard in ThreadStandard::ALL {
            for size in table(standard) {
                let found = in_hole(size.diameter, size.pitch, standard, size.tap_drill());
                assert_eq!(found, None, "{}", size.name);
            }
        }
    }

    #[test]
    fn a_thread_is_refused_where_no_tap_cuts_it() {
        // M10 x 1.5: the tap's lead 8.00, internal minor diameter 8.376,
        // pitch diameter 9.026.
        assert_eq!(
            check("M10", 4.0),
            Some((true, "err_thread_hole_too_narrow"))
        );
        assert_eq!(
            check("M10", 7.9),
            Some((true, "err_thread_hole_too_narrow"))
        );
        assert_eq!(
            check("M10", 8.3),
            Some((false, "note_thread_too_large_for_hole"))
        );
        assert_eq!(check("M10", 8.5), None);
        assert_eq!(check("M10", 9.0), None);
        assert_eq!(
            check("M10", 9.5),
            Some((false, "note_thread_shallow_in_hole"))
        );
        assert_eq!(check("M10", 10.0), Some((true, "err_thread_hole_too_wide")));
        let t = metric("M10");
        let why = in_hole(t.diameter, t.pitch, t.standard, 4.0).unwrap().why;
        assert_eq!(
            why.detail.unwrap().text(crate::i18n::Lang::En),
            "hole 4 mm, tap drill 8.5 mm"
        );
        // Values that are no numbers have a message of their own.
        assert_eq!(in_hole(f64::NAN, 1.5, ThreadStandard::Custom, 4.0), None);
        assert_eq!(in_hole(10.0, 0.0, ThreadStandard::Custom, 4.0), None);
    }

    #[test]
    fn a_kept_thread_goes_to_the_size_the_hole_is_drilled_for() {
        let m10 = metric("M10");
        assert_eq!(fitted(&m10, 8.5), Some(m10));
        assert_eq!(fitted(&m10, 5.0), Some(metric("M6")));
        // The drill on sale for M8.
        assert_eq!(fitted(&m10, 6.8), Some(metric("M8")));
        // 4 mm is no metric tap drill: a plain hole.
        assert_eq!(fitted(&m10, 4.0), None);
        // Typed values stay typed.
        let typed = Thread {
            pitch: 1.0,
            standard: ThreadStandard::Custom,
            ..m10
        };
        let got = fitted(&typed, 5.0).unwrap();
        assert_eq!((got.diameter, got.pitch), (6.0, 1.0));
        assert_eq!(got.standard, ThreadStandard::Custom);
        assert_eq!(name_of(&m10), "M10");
        assert_eq!(name_of(&typed), "10 x 1");
    }
}
