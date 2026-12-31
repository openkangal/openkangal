// SPDX-License-Identifier: AGPL-3.0-or-later
//! The balance of the energy of a run through time, the same for steps with
//! equations and without. Design: `docs/design/impact.md`, "Quality".

use std::fmt;

/// The largest energy that a run made or lost, against what it was given.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Balance {
    /// The energy too much (above zero) or missing where it is furthest off
    /// in the whole run, N mm. Infinite when the numbers broke down.
    pub off: f64,
    /// When it was that far off, s.
    pub time: f64,
    /// The most the run was given: the motion and strain of the start with
    /// the work of loads and moved supports, at the time their sum is
    /// largest, N mm. Nothing that was found is in it, or a run that makes
    /// energy would be measured by its own error.
    pub given: f64,
}

/// One N mm in J.
const JOULE: f64 = 1e-3;

impl Balance {
    /// From `[time, found, given]` at the times of a run.
    pub fn of(times: impl Iterator<Item = [f64; 3]>) -> Balance {
        let mut out = Balance {
            off: 0.0,
            time: 0.0,
            given: 0.0,
        };
        for [time, found, given] in times {
            let off = found - given;
            if !off.is_finite() {
                out.off = f64::INFINITY;
                out.time = time;
                return out;
            }
            if off.abs() > out.off.abs() {
                out.off = off;
                out.time = time;
            }
            out.given = out.given.max(given);
        }
        out
    }

    /// The size of what is off as a part of what was given. Infinite when
    /// there is energy though none was given; 0 when all is at rest.
    pub fn share(&self) -> f64 {
        if self.off == 0.0 {
            0.0
        } else if self.given > 0.0 {
            self.off.abs() / self.given
        } else {
            f64::INFINITY
        }
    }
}

impl fmt::Display for Balance {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (off, given) = (self.off * JOULE, self.given * JOULE);
        if !off.is_finite() {
            return write!(f, "the energy grew without bound at {:.3e} s", self.time);
        }
        write!(f, "the energy is off by at most {off:.3e} J, ")?;
        if self.share().is_finite() {
            let part = 100.0 * self.share();
            write!(f, "{part:.2} % of the {given:.3e} J given")?;
        } else {
            write!(f, "though none was given")?;
        }
        write!(f, ", at {:.3e} s", self.time)
    }
}

#[cfg(test)]
mod tests {
    use super::Balance;

    #[test]
    fn what_was_found_does_not_count_as_given() {
        let blown = Balance::of([[0.0, 2.0, 2.0], [1.0, 1e9, 2.5]].into_iter());
        assert_eq!(blown.given, 2.5);
        assert!(blown.share() > 1e8);
    }

    /// An error that is gone at the end is told with its time.
    #[test]
    fn an_early_error_is_seen() {
        let times = [
            [0.0, 0.0, 0.0],
            [1e-6, 3.0, 2.0],
            [2e-6, 4.0, 4.5],
            [3e-6, 100.0, 100.0],
        ];
        let early = Balance::of(times.into_iter());
        assert_eq!((early.off, early.time, early.given), (1.0, 1e-6, 100.0));
        assert_eq!(early.share(), 0.01);
        let text = early.to_string();
        for part in ["1.000e-3 J", "1.00 %", "at 1.000e-6 s"] {
            assert!(text.contains(part), "{text}");
        }
    }

    #[test]
    fn nothing_given_divides_by_nothing() {
        let rest = Balance::of([[0.0; 3]; 3].into_iter());
        assert_eq!(rest.share(), 0.0);
        assert!(rest.to_string().contains("0.00 %"));
        let made = Balance::of([[0.0; 3], [1.0, 1.0, 0.0]].into_iter());
        assert_eq!(made.share(), f64::INFINITY);
        assert!(made.to_string().contains("none was given"));
        for broken in [f64::NAN, f64::INFINITY] {
            let out = Balance::of([[1.0; 3], [2.0, broken, 1.0]].into_iter());
            assert_eq!(out.share(), f64::INFINITY);
        }
    }
}
