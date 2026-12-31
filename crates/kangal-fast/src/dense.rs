// SPDX-License-Identifier: AGPL-3.0-or-later
//! Small full matrices, by rows: least squares by reflections (Householder
//! 1958), solving, and the main directions of a symmetric one (Jacobi 1846).

/// A column whose own part is less than this of its size follows from the
/// others.
const OWN: f64 = 1e-12;
const SWEEPS: usize = 60;

pub(crate) fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

pub(crate) fn times(a: &[Vec<f64>], x: &[f64]) -> Vec<f64> {
    a.iter().map(|r| dot(r, x)).collect()
}

/// The `x` with the least squares of `rows x - b` for each column of `rhs`
/// (a row for each row): a row of `x` for each unknown. None: too few rows, or
/// an unknown that follows from the others.
pub(crate) fn least(rows: &[Vec<f64>], rhs: &[Vec<f64>]) -> Option<Vec<Vec<f64>>> {
    let (m, n) = (rows.len(), rows.first()?.len());
    if m < n || n == 0 {
        return None;
    }
    let k = rhs.first()?.len();
    let mut a: Vec<Vec<f64>> = (rows.iter().zip(rhs))
        .map(|(r, b)| r.iter().chain(b).copied().collect())
        .collect();
    let size = |a: &[Vec<f64>], c: usize, from: usize| {
        a[from..].iter().map(|r| r[c] * r[c]).sum::<f64>().sqrt()
    };
    let whole: Vec<f64> = (0..n).map(|c| size(&a, c, 0)).collect();
    for c in 0..n {
        let own = size(&a, c, c);
        // Also when it is no number.
        if !(own > OWN * whole[c]) {
            return None;
        }
        let end = if a[c][c] > 0.0 { -own } else { own };
        let mut v: Vec<f64> = a[c..].iter().map(|r| r[c]).collect();
        v[0] -= end;
        let square = dot(&v, &v);
        for j in c..n + k {
            let along: f64 = v.iter().zip(&a[c..]).map(|(v, r)| v * r[j]).sum();
            let turn = 2.0 * along / square;
            for (v, r) in v.iter().zip(&mut a[c..]) {
                r[j] -= turn * v;
            }
        }
    }
    let mut x = vec![vec![0.0; k]; n];
    for r in (0..n).rev() {
        for b in 0..k {
            let known: f64 = (r + 1..n).map(|c| a[r][c] * x[c][b]).sum();
            x[r][b] = (a[r][n + b] - known) / a[r][r];
        }
    }
    let is_number = x.iter().flatten().all(|v| v.is_finite());
    is_number.then_some(x)
}

/// The same for one right side.
pub(crate) fn least_one(rows: &[Vec<f64>], b: &[f64]) -> Option<Vec<f64>> {
    let rhs: Vec<Vec<f64>> = b.iter().map(|v| vec![*v]).collect();
    Some(least(rows, &rhs)?.into_iter().map(|r| r[0]).collect())
}

/// The strengths of a symmetric matrix, the largest first, and the direction
/// of each.
pub(crate) fn directions(mut a: Vec<Vec<f64>>) -> Vec<(f64, Vec<f64>)> {
    let n = a.len();
    let mut v: Vec<Vec<f64>> = (0..n)
        .map(|r| (0..n).map(|c| f64::from(u8::from(r == c))).collect())
        .collect();
    for _ in 0..SWEEPS {
        let off: f64 = (0..n)
            .flat_map(|r| (0..r).map(move |c| (r, c)))
            .map(|(r, c)| a[r][c] * a[r][c])
            .sum();
        let whole: f64 = (0..n).map(|r| a[r][r] * a[r][r]).sum();
        if !(off > 1e-32 * whole) {
            break;
        }
        for p in 0..n {
            for q in p + 1..n {
                if a[p][q] == 0.0 {
                    continue;
                }
                let half = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
                let t = half.signum() / (half.abs() + (half * half + 1.0).sqrt());
                let c = 1.0 / (t * t + 1.0).sqrt();
                let s = t * c;
                for row in a.iter_mut().chain(&mut v) {
                    let (x, y) = (row[p], row[q]);
                    (row[p], row[q]) = (c * x - s * y, s * x + c * y);
                }
                for i in 0..n {
                    let (x, y) = (a[p][i], a[q][i]);
                    (a[p][i], a[q][i]) = (c * x - s * y, s * x + c * y);
                }
            }
        }
    }
    let of = |i: usize| (a[i][i], v.iter().map(|r| r[i]).collect::<Vec<f64>>());
    let mut out: Vec<(f64, Vec<f64>)> = (0..n).map(of).collect();
    out.sort_by(|a, b| b.0.total_cmp(&a.0));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_comes_back_and_a_doubled_column_is_refused() {
        let rows: Vec<Vec<f64>> = (0..5).map(|i| vec![1.0, f64::from(i)]).collect();
        let b: Vec<f64> = (0..5).map(|i| 3.0 - 2.0 * f64::from(i)).collect();
        let x = least_one(&rows, &b).unwrap();
        assert!((x[0] - 3.0).abs() < 1e-13 && (x[1] + 2.0).abs() < 1e-13);
        let twice: Vec<Vec<f64>> = rows.iter().map(|r| vec![r[1], 2.0 * r[1]]).collect();
        assert!(least_one(&twice, &b).is_none());
        assert!(least_one(&rows[..1], &b[..1]).is_none());
    }

    #[test]
    fn main_directions_of_two_by_two() {
        let own = directions(vec![vec![2.0, 1.0], vec![1.0, 2.0]]);
        assert!((own[0].0 - 3.0).abs() < 1e-14 && (own[1].0 - 1.0).abs() < 1e-14);
        assert!((own[0].1[0] - own[0].1[1]).abs() < 1e-14);
    }
}
