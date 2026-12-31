// SPDX-License-Identifier: AGPL-3.0-or-later
//! A running schedule: rows of numbers over time, the first column the time in
//! s, which does not fall (docs/patterns/study-kinds.md, "Running schedules").
//! Straight between two rows; two rows at one time are a jump; before the first
//! and after the last row the values stay.

/// The values of `rows` at `time`, with the time in front; at a jump those after
/// it. `None` without rows.
pub fn at(rows: &[Vec<f64>], time: f64) -> Option<Vec<f64>> {
    let after = rows.partition_point(|r| r[0] <= time);
    let mut out = match (after.checked_sub(1), rows.get(after)) {
        (None, first) => first?.clone(),
        (Some(k), None) => rows[k].clone(),
        (Some(k), Some(next)) => {
            let part = (time - rows[k][0]) / (next[0] - rows[k][0]);
            between(&rows[k], next, part)
        }
    };
    out[0] = time;
    Some(out)
}

fn between(a: &[f64], b: &[f64], part: f64) -> Vec<f64> {
    a.iter().zip(b).map(|(a, b)| a + part * (b - a)).collect()
}

/// The rows at rising times, for values that do not follow them evenly: where
/// something changes, `pieces` steps from row to row, else only its ends. After a
/// jump the time is a millionth later.
pub fn sampled(rows: &[Vec<f64>], pieces: usize) -> Vec<Vec<f64>> {
    let mut out: Vec<Vec<f64>> = Vec::new();
    for r in rows {
        let Some(last) = out.last().cloned() else {
            out.push(r.clone());
            continue;
        };
        let mut next = r.clone();
        let soon = last[0] + 1e-6 * last[0].abs().max(1.0);
        if next[0] <= soon {
            next[0] = soon;
        } else if last[1..] != next[1..] {
            let step = |i: usize| between(&last, &next, i as f64 / pieces as f64);
            out.extend((1..pieces).map(step));
        }
        out.push(next);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows() -> Vec<Vec<f64>> {
        vec![vec![1.0, 0.0], vec![3.0, 10.0], vec![3.0, 4.0]]
    }

    #[test]
    fn it_is_straight_jumps_and_stays() {
        let value = |t| at(&rows(), t).unwrap()[1];
        assert_eq!([0.0, 2.0, 3.0, 9.0].map(value), [0.0, 5.0, 4.0, 4.0]);
        assert_eq!(at(&[], 1.0), None);
    }

    #[test]
    fn sampled_times_rise_even_at_a_jump() {
        let found = sampled(&rows(), 4);
        assert_eq!(found.len(), 6);
        assert!(found.windows(2).all(|w| w[1][0] > w[0][0]));
        assert_eq!(found[2], vec![2.0, 5.0]);
        assert_eq!(found[5][1], 4.0);
        // Nothing changes: only the ends.
        assert_eq!(sampled(&[vec![0.0, 1.0], vec![9.0, 1.0]], 4).len(), 2);
    }
}
