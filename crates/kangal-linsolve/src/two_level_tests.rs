// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the two-level preconditioner on a chain of springs: every second
//! node is a coarse one. (On elements: `kangal-fe`, `tests/iterative.rs`.)

use super::*;

/// `v` on the diagonal.
fn scaled(v: f64) -> Block {
    [v, 0.0, 0.0, 0.0, v, 0.0, 0.0, 0.0, v]
}

/// Nodes in a row, each joined to the next by a stiff spring; node 0 held.
fn chain(n: usize) -> BlockCsr {
    let mut ptr = vec![0];
    let mut cols = Vec::new();
    for i in 0..n {
        cols.extend((i.saturating_sub(1)..=(i + 1).min(n - 1)).map(|c| c as u32));
        ptr.push(cols.len());
    }
    let mut a = BlockCsr::zero(ptr, cols);
    for i in 0..n - 1 {
        for (r, c, v) in [
            (i, i, 1.0),
            (i + 1, i + 1, 1.0),
            (i, i + 1, -1.0),
            (i + 1, i, -1.0),
        ] {
            let k = a.position(r, c).unwrap();
            for (s, v) in a.vals[k].iter_mut().zip(scaled(v)) {
                *s += v;
            }
        }
    }
    let mut held = vec![false; 3 * n];
    held[..3].fill(true);
    a.hold(&held);
    a
}

#[test]
fn the_iterations_do_not_grow_with_the_length() {
    for n in [101, 1601] {
        let a = chain(n);
        let coarse = n / 2 + 1;
        let mut p = Prolongation::new(coarse);
        for i in 0..n {
            let c = (i / 2) as u32;
            match i {
                0 => p.push([]),
                1 => p.push([(1, scaled(0.5))]),
                _ if i % 2 == 0 => p.push([(c, scaled(1.0))]),
                _ => p.push([(c, scaled(0.5)), (c + 1, scaled(0.5))]),
            }
        }
        let levels = TwoLevel::new(&a, p, usize::MAX, &never).unwrap();
        // A unit force along y at the end: node `i` moves by `i`.
        let mut b = vec![0.0; 3 * n];
        b[3 * n - 2] = 1.0;
        let r = pcg_with(&a, &levels.of(&a), &b, 1e-10, 40, &never).unwrap();
        println!("{n} nodes: {} iterations", r.iterations);
        for (i, u) in r.x.chunks_exact(3).enumerate() {
            assert!((u[1] - i as f64).abs() < 1e-6 * n as f64);
            assert!(u[0].abs() < 1e-9 && u[2].abs() < 1e-9);
        }
    }
}

#[test]
fn too_little_memory_is_refused() {
    let a = chain(101);
    let mut p = Prolongation::new(101);
    for i in 0..101 {
        p.push((i > 0).then(|| (i as u32, scaled(1.0))));
    }
    let out = TwoLevel::new(&a, p, 100, &never);
    assert!(matches!(out.err(), Some(SolveError::TooLarge(n)) if n > 100));
}
