// SPDX-License-Identifier: AGPL-3.0-or-later
use super::{gcr, Goal, Matrix, Multigrid, Pattern};

/// The Laplace matrix of a cube of `n`³ cells, held at one side, with a wind
/// along x.
fn cube(n: usize, wind: f64, held: bool) -> Matrix {
    let id = |i: usize, j: usize, k: usize| (i + n * (j + n * k)) as u32;
    let mut pairs = Vec::new();
    for k in 0..n {
        for j in 0..n {
            for i in 0..n {
                if i + 1 < n {
                    pairs.push((id(i, j, k), id(i + 1, j, k), wind));
                }
                if j + 1 < n {
                    pairs.push((id(i, j, k), id(i, j + 1, k), 0.0));
                }
                if k + 1 < n {
                    pairs.push((id(i, j, k), id(i, j, k + 1), 0.0));
                }
            }
        }
    }
    let p = Pattern::new(n * n * n, pairs.iter().map(|p| (p.0, p.1)));
    let mut m = Matrix::zero(&p);
    for (e, (a, b, w)) in pairs.iter().enumerate() {
        m.add_pair(e, *a, *b, 1.0, 1.0 + w);
    }
    if held {
        (0..n * n).for_each(|c| m.add_diag(c * n, 2.0 + wind));
    }
    m
}

fn rounds(m: Matrix, b: &[f64]) -> usize {
    let grid = Multigrid::new(m);
    let mut x = vec![0.0; b.len()];
    for round in 1..=60 {
        let goal = Goal {
            part: 1e-8,
            rounds: round,
        };
        x.fill(0.0);
        if gcr(&grid, b, &mut x, goal) <= 1e-8 {
            return round;
        }
    }
    panic!("no convergence");
}

#[test]
fn rounds_hardly_grow_with_the_cells() {
    let load = |n: usize| vec![1.0; n * n * n];
    let small = rounds(cube(10, 0.0, true), &load(10));
    let large = rounds(cube(40, 0.0, true), &load(40));
    assert!(large <= small + 8 && large <= 22, "{small} then {large}");
    let windy = rounds(cube(30, 20.0, true), &load(30));
    assert!(windy <= 16, "{windy}");
}

/// Nothing holds the level of the unknown: the load must have the mean zero,
/// and the solution is one of many.
#[test]
fn a_closed_room_is_solved_too() {
    let n = 20;
    let b: Vec<f64> = (0..n * n * n)
        .map(|c| if c % n < n / 2 { 1.0 } else { -1.0 })
        .collect();
    let count = rounds(cube(n, 0.0, false), &b);
    assert!(count <= 20, "{count}");
}

/// Large enough for several threads and several blocks of rows.
#[test]
fn the_number_of_threads_changes_nothing() {
    let solved = || {
        let n = 45;
        let grid = Multigrid::new(cube(n, 3.0, true));
        let b: Vec<f64> = (0..n * n * n).map(|i| (i % 7) as f64).collect();
        let mut x = vec![0.0; b.len()];
        let goal = Goal {
            part: 1e-10,
            rounds: 60,
        };
        assert!(gcr(&grid, &b, &mut x, goal) <= 1e-10);
        x
    };
    let many = solved();
    crate::limit_threads(1);
    let one = solved();
    crate::limit_threads(usize::MAX);
    assert_eq!(many, one);
}

/// Cells a thousand times as long as high in columns: swept one by one a disturbance goes a
/// cell a round; solved as columns it is gone after a few.
#[test]
fn flat_cells_are_solved_column_by_column() {
    let (wide, high) = (12u32, 30u32);
    let id = |i: u32, k: u32| i * high + k;
    let mut pairs = Vec::new();
    for i in 0..wide {
        for k in 0..high {
            if k + 1 < high {
                pairs.push((id(i, k), id(i, k + 1), 1e3));
            }
            if i + 1 < wide {
                pairs.push((id(i, k), id(i + 1, k), 1e-3));
            }
        }
    }
    let columns: Vec<[u32; 2]> = (0..wide).map(|i| [id(i, 0), id(i, 0) + high]).collect();
    let left_after = |columns: &[[u32; 2]]| {
        let n = (wide * high) as usize;
        let ends = pairs.iter().map(|p| (p.0, p.1));
        let mut m = Matrix::zero(&Pattern::with_columns(n, ends, columns));
        for (e, (a, b, w)) in pairs.iter().enumerate() {
            m.add_pair(e, *a, *b, *w, *w);
        }
        (0..wide).for_each(|i| m.add_diag(id(i, 0) as usize, 2e3));
        let (b, mut x) = (vec![1.0; n], vec![0.0; n]);
        (0..3).for_each(|_| super::sweep(&m, &b, &mut x));
        let mut left = vec![0.0; n];
        m.residual(&b, &x, &mut left);
        left.iter().fold(0.0, |a: f64, v| a.max(v.abs()))
    };
    let (one_by_one, together) = (left_after(&[]), left_after(&columns));
    assert!(together < 1e-6, "{together}");
    assert!(one_by_one > 1e-2, "{one_by_one}");
}
