// SPDX-License-Identifier: AGPL-3.0-or-later
//! A chain of lines cut into the dashes of a pattern that runs on from one
//! line to the next (docs/design/drafting.md §5): only where a line is seen,
//! and never more dashes than can be told apart, however long the line is.

/// The most repeats of a pattern that one line is cut into: beyond it the
/// line is drawn through.
const REPEATS: f64 = 100_000.0;

/// Walks along a chain of lines. Lengths are in any one unit.
pub struct Dashes<'a> {
    /// Dash, gap, dash, gap ...; empty: drawn through.
    pattern: &'a [f64],
    /// The length after which the pattern repeats; 0: drawn through.
    period: f64,
    /// Where in the pattern the next line begins.
    at: f64,
}

impl<'a> Dashes<'a> {
    /// A `pattern` that has no length, or a part that is no length, is drawn
    /// through.
    pub fn new(pattern: &'a [f64]) -> Dashes<'a> {
        let sound = pattern.iter().all(|p| p.is_finite() && *p >= 0.0);
        let period: f64 = pattern.iter().sum();
        Dashes {
            pattern,
            period: if sound && period.is_finite() {
                period
            } else {
                0.0
            },
            at: 0.0,
        }
    }

    /// The dashes of the next line of the chain, `long`, between the two
    /// distances from its start it is `seen` in: each from where to where. A
    /// line whose length is no number has none.
    pub fn next(&mut self, long: f64, seen: [f64; 2]) -> Vec<[f64; 2]> {
        if !(long.is_finite() && long > 0.0) {
            return Vec::new();
        }
        let start = self.at;
        if self.period > 0.0 {
            self.at = (start + long).rem_euclid(self.period);
        }
        let (from, to) = (seen[0].max(0.0), seen[1].min(long));
        if from >= to {
            return Vec::new();
        }
        let span = to - from;
        if !(self.period > 0.0 && span / self.period <= REPEATS) {
            return vec![[from, to]];
        }
        let mut out = Vec::new();
        // Counted from `from`: far along a line a dash would be lost in the
        // rounding, and the walk would stand still.
        let mut walked = -(start + from).rem_euclid(self.period);
        for (k, part) in self.pattern.iter().enumerate().cycle() {
            if walked >= span {
                break;
            }
            let end = walked + part;
            if k % 2 == 0 && end > walked.max(0.0) {
                out.push([from + walked.max(0.0), from + end.min(span)]);
            }
            walked = end;
        }
        out
    }

    /// [`Dashes::next`] of a line seen all along.
    pub fn whole(&mut self, long: f64) -> Vec<[f64; 2]> {
        self.next(long, [0.0, long])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pattern_runs_on_round_a_corner() {
        let mut d = Dashes::new(&[4.0, 2.0]);
        assert_eq!(d.whole(10.0), [[0.0, 4.0], [6.0, 10.0]]);
        // The second dash ended with the first line: a gap comes first.
        assert_eq!(d.whole(10.0), [[2.0, 6.0], [8.0, 10.0]]);
    }

    #[test]
    fn only_what_is_seen_is_cut_and_the_pattern_stays_in_its_place() {
        let mut d = Dashes::new(&[4.0, 2.0]);
        assert_eq!(d.next(6e9, [3e9 - 1.0, 3e9 + 7.0]).len(), 2);
        assert_eq!(d.next(12.0, [5.0, 9.0]), [[6.0, 9.0]]);
        assert!(d.next(12.0, [13.0, 20.0]).is_empty());
    }

    /// Ends for every length a line can have.
    #[test]
    fn a_line_without_end_and_a_pattern_without_length_end() {
        let mut d = Dashes::new(&[4.0, 2.0]);
        for long in [f64::INFINITY, f64::NAN, -1.0, 0.0] {
            assert!(d.whole(long).is_empty(), "{long}");
        }
        assert_eq!(d.whole(1e17), [[0.0, 1e17]], "drawn through");
        // 1e17 mm along, the walk still moves.
        assert!(!d.next(1e18, [1e17, 1e17 + 64.0]).is_empty());
        let none: [&[f64]; 4] = [&[], &[0.0, 0.0], &[f64::NAN, 1.0], &[-1.0, 3.0]];
        for pattern in none {
            assert_eq!(Dashes::new(pattern).whole(8.0), [[0.0, 8.0]]);
        }
    }

    /// The edges of an ordinary drawing: lengths and dashes that no binary
    /// number holds leave a rest at nearly every corner. None of them may
    /// keep the walk where it is, and nothing of a line is dashed twice.
    #[test]
    fn the_lines_of_an_ordinary_view_come_out_dash_by_dash() {
        let patterns: [&[f64]; 3] = [&[3.0, 0.75], &[4.2, 1.05], &[6.0, 0.75, 0.125, 0.75]];
        for pattern in patterns {
            let period: f64 = pattern.iter().sum();
            let mut d = Dashes::new(pattern);
            let mut walked = 0.0;
            for k in 1..20_000 {
                let long = f64::from(k % 977) * 0.1 + 0.1 / 3.0;
                let cuts = d.whole(long);
                let most = (long / period + 2.0) * pattern.len() as f64;
                assert!(cuts.len() as f64 <= most, "{long}: {}", cuts.len());
                let mut end = 0.0;
                for [from, to] in cuts {
                    assert!(end <= from && from < to && to <= long, "{long}");
                    end = to;
                }
                walked += long;
                let off = (d.at - walked.rem_euclid(period)).abs();
                assert!(off.min(period - off) < 1e-6, "the pattern runs on");
            }
        }
    }
}
