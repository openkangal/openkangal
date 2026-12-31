// SPDX-License-Identifier: AGPL-3.0-or-later
//! A motion told by a table: times (or angles) and values, and how it goes
//! from one row to the next (docs/design/kinematics.md, "Laws"). Every piece
//! is a polynomial, so speed and acceleration are exact.

use crate::lift::bends;
use crate::{Law, MotionError};

/// How a motion goes between the rows of its table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Between {
    /// It rests at every row and goes from one to the next without a jump of
    /// the acceleration: `u^3 (10 - 15 u + 6 u^2)`, at the most 1.875 h/T fast
    /// and 5.7735 h/T^2 quick.
    Rest,
    /// Through the rows without going beyond them: the slopes of Fritsch and
    /// Carlson (1980). The acceleration jumps at the rows.
    Steady,
    /// Speed and acceleration without a jump (a cubic spline). It may go
    /// beyond the rows: [`beyond`].
    Smooth,
}

/// A piece from its start on: value = c0 + c1 t + ... + c5 t^5.
type Piece = [f64; 6];

/// The motion through `points` (time, value), whose times rise. Before the
/// first and after the last it stands still there; `again`: the table begins
/// anew after its last row, which then has the value of the first.
pub fn table(points: &[[f64; 2]], between: Between, again: bool) -> Result<Law, MotionError> {
    let bad = |why: &str| Err(MotionError::BadValue(format!("a table of a motion {why}")));
    if points.len() < 2 || points.iter().flatten().any(|v| !v.is_finite()) {
        return bad("with fewer than two rows");
    }
    if points.windows(2).any(|w| w[1][0] <= w[0][0]) {
        return bad("whose times do not rise");
    }
    let n = points.len() - 1;
    let most = points
        .iter()
        .map(|p| p[1].abs())
        .fold(0.0, kangal_field::larger);
    if again && (points[n][1] - points[0][1]).abs() > 1e-9 * most {
        return bad("that is to repeat and does not end where it begins");
    }
    if again && between == Between::Smooth && n < 3 {
        return bad("that is to repeat smoothly with fewer than four rows");
    }
    let long: Vec<f64> = points.windows(2).map(|w| w[1][0] - w[0][0]).collect();
    let rise: Vec<f64> = points.windows(2).map(|w| w[1][1] - w[0][1]).collect();
    let pieces: Vec<Piece> = match between {
        Between::Rest => (0..n)
            .map(|i| {
                let (h, t) = (rise[i], long[i]);
                let [c, d, e] = [10.0 * h, -15.0 * h, 6.0 * h];
                let third = t * t * t;
                [
                    points[i][1],
                    0.0,
                    0.0,
                    c / third,
                    d / (third * t),
                    e / (third * t * t),
                ]
            })
            .collect(),
        Between::Steady => {
            let slopes = steady(&long, &rise, again);
            (0..n)
                .map(|i| cubic(points[i][1], long[i], rise[i], [slopes[i], slopes[i + 1]]))
                .collect()
        }
        Between::Smooth => {
            let mut bent = if again {
                bends(points)
            } else {
                natural(&long, &rise)
            };
            bent.resize(n, 0.0);
            bent.push(if again { bent[0] } else { 0.0 });
            let of = |i: usize| {
                let (t, a, b) = (long[i], bent[i], bent[i + 1]);
                let slope = rise[i] / t - t * (2.0 * a + b) / 6.0;
                [points[i][1], slope, 0.5 * a, (b - a) / (6.0 * t), 0.0, 0.0]
            };
            (0..n).map(of).collect()
        }
    };
    let points = points.to_vec();
    Ok(Law::new(move |time| {
        let (first, last) = (points[0], points[n]);
        let time = match again {
            true => first[0] + (time - first[0]).rem_euclid(last[0] - first[0]),
            false if time < first[0] => return [first[1], 0.0, 0.0],
            false if time > last[0] => return [last[1], 0.0, 0.0],
            false => time,
        };
        let i = points.partition_point(|p| p[0] <= time).clamp(1, n) - 1;
        at(&pieces[i], time - points[i][0])
    }))
}

/// Value, speed and acceleration of `piece` at `t`.
fn at(piece: &Piece, t: f64) -> [f64; 3] {
    let [mut value, mut speed, mut half] = [0.0; 3];
    for c in piece.iter().rev() {
        half = half * t + speed;
        speed = speed * t + value;
        value = value * t + c;
    }
    [value, speed, 2.0 * half]
}

/// The cubic from `from` by `h` in `t` with these slopes at its ends.
fn cubic(from: f64, t: f64, h: f64, [a, b]: [f64; 2]) -> Piece {
    let d = h / t;
    [
        from,
        a,
        (3.0 * d - 2.0 * a - b) / t,
        (a + b - 2.0 * d) / (t * t),
        0.0,
        0.0,
    ]
}

/// The slopes at the rows with which no piece goes beyond its two rows.
fn steady(long: &[f64], rise: &[f64], again: bool) -> Vec<f64> {
    let n = long.len();
    let d: Vec<f64> = rise.iter().zip(long).map(|(h, t)| h / t).collect();
    let middle = |a: f64, b: f64| if a * b > 0.0 { 0.5 * (a + b) } else { 0.0 };
    let mut m = vec![0.0; n + 1];
    (m[0], m[n]) = (d[0], d[n - 1]);
    if again {
        let both = middle(d[n - 1], d[0]);
        (m[0], m[n]) = (both, both);
    }
    for i in 1..n {
        m[i] = middle(d[i - 1], d[i]);
    }
    // Twice, for the last piece of a table that repeats bears on the first.
    for _ in 0..if again { 2 } else { 1 } {
        for i in 0..n {
            if d[i] == 0.0 {
                (m[i], m[i + 1]) = (0.0, 0.0);
                continue;
            }
            let far = (m[i] / d[i]).hypot(m[i + 1] / d[i]);
            if far > 3.0 {
                m[i] *= 3.0 / far;
                m[i + 1] *= 3.0 / far;
            }
        }
        if again {
            let least = if m[0].abs() < m[n].abs() { m[0] } else { m[n] };
            (m[0], m[n]) = (least, least);
        }
    }
    m
}

/// The second changes at the rows of a line that ends straight.
fn natural(long: &[f64], rise: &[f64]) -> Vec<f64> {
    let n = long.len();
    let mut pivot = vec![1.0; n + 1];
    let mut out = vec![0.0; n + 1];
    for i in 1..n {
        let by = if i > 1 {
            long[i - 1] / pivot[i - 1]
        } else {
            0.0
        };
        pivot[i] = 2.0 * (long[i - 1] + long[i]) - by * long[i - 1];
        out[i] = 6.0 * (rise[i] / long[i] - rise[i - 1] / long[i - 1]) - by * out[i - 1];
    }
    for i in (1..n).rev() {
        out[i] = (out[i] - long[i] * out[i + 1]) / pivot[i];
    }
    out
}

/// How far `law` goes beyond the least and the greatest value of its table.
pub fn beyond(points: &[[f64; 2]], law: &Law) -> f64 {
    const LOOKS: u32 = 64;
    let values = || points.iter().map(|p| p[1]);
    let (low, high) = (
        values().fold(f64::INFINITY, f64::min),
        values().fold(f64::NEG_INFINITY, f64::max),
    );
    let over = |w: &[[f64; 2]]| {
        let looks =
            (1..LOOKS).map(|k| w[0][0] + (w[1][0] - w[0][0]) * f64::from(k) / f64::from(LOOKS));
        let far = looks.map(|t| law.at(t)[0]);
        far.fold(0.0, |m: f64, v| m.max(v - high).max(low - v))
    };
    let most = points.windows(2).map(over).fold(0.0, kangal_field::larger);
    // Rounding is not going beyond.
    if most <= 1e-9 * (high - low) {
        0.0
    } else {
        most
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(is: f64, want: f64, by: f64) {
        assert!((is - want).abs() <= by, "{is} is not {want}");
    }

    /// Known answers: methods, Q53.
    #[test]
    fn a_step_rests_at_both_ends() {
        let law = table(&[[0.0, 0.0], [2.0, 10.0]], Between::Rest, false).unwrap();
        let [value, speed, bend] = law.at(1.0);
        near(value, 5.0, 1e-12);
        near(speed, 1.875 * 10.0 / 2.0, 1e-12);
        near(bend, 0.0, 1e-12);
        near(
            law.at(2.0 * 0.211_324_865_4)[2],
            5.773503 * 10.0 / 4.0,
            1e-5,
        );
        for t in [-1.0, 0.0, 2.0, 3.0] {
            let [_, speed, bend] = law.at(t);
            near(speed, 0.0, 1e-12);
            near(bend, 0.0, 1e-11);
        }
        // A quarter turn in 1 s, held 2 s, and back.
        let rows = [[0.0, 0.0], [1.0, 90.0], [3.0, 90.0], [4.0, 0.0]];
        let law = table(&rows, Between::Rest, true).unwrap();
        for (t, want) in [
            (0.25, 9.316406),
            (0.5, 45.0),
            (2.0, 90.0),
            (3.5, 45.0),
            (4.5, 45.0),
        ] {
            near(law.at(t)[0], want, 1e-6);
        }
    }

    #[test]
    fn a_steady_line_never_goes_beyond_its_rows() {
        let rows = [
            [0.0, 0.0],
            [1.0, 0.0],
            [2.0, 1.0],
            [3.0, 9.0],
            [4.0, 10.0],
            [5.0, 10.0],
        ];
        let law = table(&rows, Between::Steady, false).unwrap();
        for (t, slope) in [
            (0.0, 0.0),
            (1.0, 0.0),
            (2.0, 3.0),
            (3.0, 3.0),
            (4.0, 0.0),
            (5.0, 0.0),
        ] {
            near(law.at(t)[1], slope, 1e-12);
        }
        let mut last = 0.0;
        for k in 0..=500 {
            let v = law.at(f64::from(k) / 100.0)[0];
            assert!((last - 1e-12..=10.0 + 1e-12).contains(&v), "{k}: {v}");
            last = v;
        }
        assert_eq!(beyond(&rows, &law), 0.0);
        let smooth = table(&rows, Between::Smooth, false).unwrap();
        assert!(beyond(&rows, &smooth) > 0.1);
    }

    /// A smooth line has a speed and an acceleration without a jump, and they
    /// are the changes of its values.
    #[test]
    fn a_smooth_line_has_no_jump_at_its_rows() {
        let rows = [[0.0, 1.0], [0.7, 3.0], [1.1, -2.0], [2.0, 0.5], [2.6, 1.0]];
        for again in [false, true] {
            let law = table(&rows, Between::Smooth, again).unwrap();
            let h = 1e-6;
            for [t, value] in &rows[1..4] {
                near(law.at(*t)[0], *value, 1e-12);
                let (before, after) = (law.at(t - h), law.at(t + h));
                near(before[1], after[1], 1e-3);
                near(before[2], after[2], 1e-2);
                near((after[0] - before[0]) / (2.0 * h), law.at(*t)[1], 1e-3);
            }
            if again {
                near(law.at(0.0)[1], law.at(2.6 - 1e-9)[1], 1e-6);
                near(law.at(0.0)[2], law.at(2.6 - 1e-9)[2], 1e-5);
            }
        }
    }

    #[test]
    fn a_table_that_tells_no_motion_is_refused() {
        let no = |rows: &[[f64; 2]], between, again| table(rows, between, again).is_err();
        assert!(no(&[[0.0, 1.0]], Between::Rest, false));
        assert!(no(&[[0.0, 1.0], [0.0, 2.0]], Between::Rest, false));
        assert!(no(&[[0.0, 1.0], [1.0, 2.0]], Between::Rest, true));
        assert!(no(
            &[[0.0, 1.0], [1.0, 2.0], [2.0, 1.0]],
            Between::Smooth,
            true
        ));
        assert!(no(&[[0.0, 1.0], [1.0, f64::NAN]], Between::Steady, false));
    }
}
