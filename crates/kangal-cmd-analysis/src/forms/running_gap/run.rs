// SPDX-License-Identifier: AGPL-3.0-or-later
//! The moments of a run that are looked at.

use kangal_analysis::course;

/// What the machine does at one moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Moment {
    /// s
    pub(super) time: f64,
    /// 1/min
    pub(super) speed: f64,
    /// So many times the other loads act.
    pub(super) share: f64,
}

impl Moment {
    fn of(row: &[f64]) -> Moment {
        Moment {
            time: row[0],
            speed: row[1],
            share: row[2],
        }
    }
}

/// About `count` moments, evenly from 0 to the end of the schedule `rows` or of
/// the temperatures, whichever is later, and every row of the schedule: both
/// sides of a jump are looked at.
pub(super) fn moments(rows: &[Vec<f64>], warm_until: f64, count: usize) -> Vec<Moment> {
    let end = rows.last().map_or(0.0, |r| r[0]).max(warm_until);
    if end <= 0.0 {
        // Nothing changes: the state it ends up in.
        return rows.last().map(|r| Moment::of(r)).into_iter().collect();
    }
    let mut all = rows.to_vec();
    let steps = count.max(2) - 1;
    for i in 0..=steps {
        let time = end * i as f64 / steps as f64;
        let known = rows.iter().any(|r| (r[0] - time).abs() < 1e-6 * end);
        all.extend(course::at(rows, time).filter(|_| !known));
    }
    all.sort_by(|a, b| a[0].total_cmp(&b[0]));
    all.iter().map(|r| Moment::of(r)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_and_even_steps_both_count() {
        let rows = [
            vec![0.0, 0.0, 0.0],
            vec![10.0, 1000.0, 1.0],
            vec![10.0, 5000.0, 1.0],
        ];
        let all = moments(&rows, 40.0, 5);
        let times: Vec<f64> = all.iter().map(|m| m.time).collect();
        assert_eq!(times, [0.0, 10.0, 10.0, 20.0, 30.0, 40.0]);
        assert_eq!(
            [all[1].speed, all[2].speed, all[5].speed],
            [1000.0, 5000.0, 5000.0]
        );
    }

    #[test]
    fn a_run_that_never_changes_is_one_state() {
        let all = moments(&[vec![0.0, 3000.0, 1.0]], 0.0, 20);
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].speed, 3000.0);
        assert_eq!(moments(&[vec![0.0, 3000.0, 1.0]], 5.0, 3).len(), 3);
    }
}
