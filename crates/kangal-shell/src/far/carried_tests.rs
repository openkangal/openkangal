// SPDX-License-Identifier: AGPL-3.0-or-later
use super::super::turn::turn;
use super::*;

/// A stiffness that gives nothing against a motion as a whole: some rows of
/// numbers, less what they have of such motions.
fn stiff(x: &[DVec3]) -> Vec<f64> {
    let n = 6 * x.len();
    // Unit columns of the six motions.
    let mut still: Vec<Vec<f64>> = Vec::new();
    for k in 0..6 {
        let mut own: Vec<f64> = (x.iter())
            .flat_map(|x| {
                let axis = DVec3::AXES[k % 3];
                let [u, t] = match k < 3 {
                    true => [axis, DVec3::ZERO],
                    false => [axis.cross(*x), axis],
                };
                [u, t]
            })
            .flat_map(|v| v.to_array())
            .collect();
        for other in &still {
            let by: f64 = own.iter().zip(other).map(|(a, b)| a * b).sum();
            own.iter_mut().zip(other).for_each(|(a, b)| *a -= by * b);
        }
        let size = own.iter().map(|v| v * v).sum::<f64>().sqrt();
        own.iter_mut().for_each(|v| *v /= size);
        still.push(own);
    }
    let mut out = vec![0.0; n * n];
    for r in 0..n + 6 {
        let mut row: Vec<f64> = (0..n)
            .map(|c| ((r * n + c) as f64 * 1.7 + (r * r) as f64 * 0.3).sin())
            .collect();
        for other in &still {
            let by: f64 = row.iter().zip(other).map(|(a, b)| a * b).sum();
            row.iter_mut().zip(other).for_each(|(a, b)| *a -= by * b);
        }
        for i in 0..n {
            for j in 0..n {
                out[i * n + j] += row[i] * row[j];
            }
        }
    }
    out
}

fn answer(k: &[f64], d: &[f64]) -> Vec<f64> {
    let rows = k.chunks_exact(d.len());
    rows.map(|row| row.iter().zip(d).map(|(k, d)| k * d).sum())
        .collect()
}

struct Case {
    drawn: Vec<DVec3>,
    k: Vec<f64>,
}

impl Case {
    fn new(count: usize) -> Case {
        let all = [
            [0.0, 0.0, 0.0],
            [2.0, 0.1, 0.0],
            [2.1, 1.5, 0.1],
            [0.1, 1.4, 0.0],
        ];
        let mut drawn: Vec<DVec3> = all[..count].iter().map(|p| DVec3::from(*p)).collect();
        if count == 2 {
            drawn[1].y = 0.0;
        }
        let k = stiff(&drawn);
        Case { drawn, k }
    }

    fn carried(&self, x: &[DVec3], turns: &[DQuat]) -> Carried {
        match self.drawn.len() {
            2 => Carried::bar(
                [self.drawn[0], self.drawn[1]],
                [x[0], x[1]],
                [turns[0], turns[1]],
                DVec3::Z,
            ),
            _ => Carried::shell(&self.drawn, x, turns),
        }
        .unwrap()
    }

    fn push(&self, x: &[DVec3], turns: &[DQuat]) -> Pushed {
        let own = self.carried(x, turns);
        own.push(&answer(&self.k, &own.own), self.k.clone())
    }

    /// Turned and moved as a whole, and each point a little besides.
    fn moved(&self, besides: f64) -> (Vec<DVec3>, Vec<DQuat>) {
        let whole = turn(DVec3::new(1.4, -0.9, 1.6));
        let off = |n: usize, k: f64| {
            DVec3::new(
                (n as f64 * 2.1 + k).sin(),
                (n as f64 * 1.3 - k).cos(),
                (n as f64 + 2.0 * k).sin(),
            ) * besides
        };
        let x = self.drawn.iter().enumerate();
        let x = x.map(|(n, x)| whole * *x + DVec3::new(3.0, 1.0, -2.0) + off(n, 0.4));
        let turns = (0..self.drawn.len()).map(|n| turn(off(n, 1.1)) * whole);
        (x.collect(), turns.collect())
    }
}

#[test]
fn a_motion_as_a_whole_costs_nothing() {
    for count in [2, 3, 4] {
        let case = Case::new(count);
        let (x, turns) = case.moved(0.0);
        let force = case.push(&x, &turns).force;
        assert!(force.iter().all(|f| f.abs() < 1e-11), "{force:?}");
    }
}

#[test]
fn any_state_is_in_balance() {
    for count in [2, 3, 4] {
        let case = Case::new(count);
        let (x, turns) = case.moved(0.1);
        let force = case.push(&x, &turns).force;
        let (mut sum, mut moment) = (DVec3::ZERO, DVec3::ZERO);
        for (x, own) in x.iter().zip(force.chunks_exact(6)) {
            let f = DVec3::from_slice(own);
            sum += f;
            moment += x.cross(f) + DVec3::from_slice(&own[3..]);
        }
        assert!(sum.length() < 1e-11 && moment.length() < 1e-10, "{moment}");
    }
}

/// Against differences; that of a bar is right as far as its strain is small.
#[test]
fn the_stiffness_is_the_slope_of_the_force() {
    for (count, besides, off) in [(2, 0.002, 1e-3), (3, 0.1, 1e-6), (4, 0.1, 1e-6)] {
        let case = Case::new(count);
        let (x, turns) = case.moved(besides);
        let k = case.push(&x, &turns).stiffness;
        let n = 6 * count;
        let step = 1e-6;
        let mut slope = vec![0.0; n * n];
        for c in 0..n {
            let at = |by: f64| {
                let (mut x, mut turns) = (x.clone(), turns.clone());
                let own = DVec3::AXES[c % 3] * by;
                match c % 6 < 3 {
                    true => x[c / 6] += own,
                    false => turns[c / 6] = turn(own) * turns[c / 6],
                }
                case.push(&x, &turns).force
            };
            for (r, (a, b)) in at(step).iter().zip(at(-step)).enumerate() {
                slope[r * n + c] = (a - b) / (2.0 * step);
            }
        }
        let size = slope.iter().fold(0.0f64, |m, v| m.max(v.abs()));
        for r in 0..n {
            for c in 0..n {
                // It is made symmetric.
                let want = 0.5 * (slope[r * n + c] + slope[c * n + r]);
                assert!((k[r * n + c] - want).abs() < off * size, "{count} {r} {c}");
            }
        }
    }
}
