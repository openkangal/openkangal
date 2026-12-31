// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the constraint equations alone. Design:
//! `docs/design/mesh-connections.md`.

use super::equations::{ConstraintSet, NoteKind};
use super::{dense, CouplingError, Transform};
use kangal_linsolve::{Cholesky, Coo};

fn name(i: usize) -> String {
    format!("u{i}")
}

fn resolve(set: &ConstraintSet, n: usize) -> Transform {
    set.resolve(n, &name).unwrap()
}

/// `u0 = 2 u1 + 1`, `u1 = 3 u2`, `u2 = u3`, in every order.
#[test]
fn chains_are_followed_to_the_end() {
    for order in [[0, 1, 2], [2, 1, 0], [1, 0, 2], [1, 2, 0]] {
        let mut set = ConstraintSet::default();
        let g = set.group("chain");
        for i in order {
            match i {
                0 => set.follow(g, 0, &[(1, 2.0)], 1.0),
                1 => set.follow(g, 1, &[(2, 3.0)], 0.0),
                _ => set.follow(g, 2, &[(3, 1.0)], 0.0),
            }
        }
        let t = resolve(&set, 4);
        assert_eq!(t.free, vec![3]);
        assert!(t.notes.is_empty());
        assert_eq!(t.expand(&[2.0]), vec![13.0, 6.0, 2.0, 2.0]);
        assert_eq!(t.expand_change(&[2.0]), vec![12.0, 6.0, 2.0, 2.0]);
    }
}

#[test]
fn rings_are_solved_and_noted() {
    let mut set = ConstraintSet::default();
    let (a, b) = (set.group("A"), set.group("B"));
    set.follow(a, 0, &[(1, 2.0)], 0.0);
    set.follow(b, 1, &[(0, 2.0)], 0.0);
    let t = resolve(&set, 3);
    // u0 = 2 u1 and u1 = 2 u0 leave only zero.
    assert_eq!(t.free, vec![2]);
    assert_eq!(t.expand(&[5.0]), vec![0.0, 0.0, 5.0]);
    let ring: Vec<_> = t
        .notes
        .iter()
        .filter(|n| n.kind == NoteKind::Cycle)
        .collect();
    assert_eq!(ring.len(), 1);
    assert!([&ring[0].group, &ring[0].with[0]].contains(&&"A".to_string()));
}

#[test]
fn redundant_equations_are_left_out_by_name() {
    let mut set = ConstraintSet::default();
    let (a, b, c) = (set.group("A"), set.group("B"), set.group("C"));
    set.follow(a, 0, &[(1, 1.0)], 0.5);
    set.follow(b, 1, &[(2, 1.0)], 0.25);
    set.relate(c, vec![(0, 2.0), (2, -2.0)], 1.5, vec![]);
    let t = resolve(&set, 3);
    assert_eq!(t.free.len(), 1);
    assert_eq!(t.notes.len(), 1);
    assert_eq!(t.notes[0].kind, NoteKind::Redundant);
    assert_eq!(t.notes[0].group, "C");
    assert_eq!(t.notes[0].with, vec!["A", "B"]);
}

#[test]
fn contradictions_name_everyone_involved() {
    let mut set = ConstraintSet::default();
    let (a, b, c) = (set.group("Bond"), set.group("Clamp"), set.group("Push"));
    set.follow(a, 0, &[(1, 1.0)], 0.0);
    set.fix(b, 1, 1.0);
    set.fix(c, 0, 3.0);
    match set.resolve(3, &name) {
        Err(CouplingError::Contradiction {
            equation,
            with,
            off,
        }) => {
            assert!(equation.contains("Push") && equation.contains("u0"));
            assert_eq!(with, vec!["Bond", "Clamp"]);
            assert!((off - 2.0).abs() < 1e-12);
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_freedom_constrained_twice_moves_to_another() {
    let mut set = ConstraintSet::default();
    let (a, b) = (set.group("A"), set.group("B"));
    set.follow(a, 0, &[(1, 1.0)], 0.0);
    set.follow(b, 0, &[(2, 1.0)], 0.0);
    let t = resolve(&set, 3);
    assert_eq!(t.free.len(), 1);
    let u = t.expand(&[4.0]);
    assert_eq!(u, vec![4.0; 3]);
    assert_eq!(t.notes[0].kind, NoteKind::ConstrainedTwice);
    assert_eq!((t.notes[0].group.as_str(), t.notes[0].count), ("B", 1));
}

#[test]
fn unknown_freedoms_are_refused() {
    let mut set = ConstraintSet::default();
    let a = set.group("A");
    set.fix(a, 7, 0.0);
    assert!(matches!(
        set.resolve(3, &name),
        Err(CouplingError::BadReference(_))
    ));
}

/// Reference: the same problem with multipliers as unknowns,
/// `[K -Cᵀ; C 0] [u; λ] = [f; g]`, by dense elimination.
#[test]
fn elimination_agrees_with_the_multiplier_system() {
    const N: usize = 9;
    // A chain of springs with a spring to ground at each node.
    let mut coo = Coo::new(N, N);
    for i in 0..N {
        coo.push(i, i, 1.0 + 0.3 * i as f64);
        if i + 1 < N {
            let k = 2.0 + i as f64;
            coo.push(i, i, k);
            coo.push(i + 1, i + 1, k);
            coo.push(i, i + 1, -k);
            coo.push(i + 1, i, -k);
        }
    }
    let k = coo.to_csr();
    let f: Vec<f64> = (0..N).map(|i| (i as f64 - 3.0) * 0.7).collect();
    let mut set = ConstraintSet::default();
    let g = set.group("g");
    set.follow(g, 0, &[(4, 0.5), (5, 0.5)], 0.1);
    set.follow(g, 4, &[(8, 2.0)], 0.0);
    set.relate(g, vec![(2, 1.0), (3, -4.0), (0, 1.0)], 0.3, vec![3, 2]);
    let t = resolve(&set, N);
    let reduced = t.reduce_matrix(&k);
    let dense_reduced = reduced.to_dense();
    let m = t.free.len();
    assert_eq!(m, N - 3);
    for r in 0..m {
        for c in 0..m {
            assert_eq!(dense_reduced[r * m + c], dense_reduced[c * m + r]);
        }
    }
    let q = Cholesky::factor(&reduced)
        .unwrap()
        .solve(&t.reduce_vector(&k, &f))
        .unwrap();
    let u = t.expand(&q);
    let mut r = vec![0.0; N];
    k.matvec(&u, &mut r);
    for (r, f) in r.iter_mut().zip(&f) {
        *r -= f;
    }
    let forces = t.multipliers(&r);
    assert!(forces.unbalanced < 1e-12);

    let size = N + 3;
    let mut a = vec![0.0; size * size];
    let kd = k.to_dense();
    let mut b = vec![0.0; size];
    for r in 0..N {
        a[r * size..r * size + N].copy_from_slice(&kd[r * N..(r + 1) * N]);
        b[r] = f[r];
    }
    for (e, eq) in set.equations.iter().enumerate() {
        for &(i, c) in &eq.terms {
            a[i * size + N + e] -= c;
            a[(N + e) * size + i] += c;
        }
        b[N + e] = eq.value;
    }
    let x = dense::solve(a, b, size, 1e-14).unwrap();
    for i in 0..N {
        assert!((x[i] - u[i]).abs() < 1e-12, "u{i}");
    }
    for e in 0..3 {
        assert!((x[N + e] - forces.values[e]).abs() < 1e-11, "force {e}");
    }
    let mut sum = [0.0; N];
    set.each_force(&forces.values, |_, i, x| sum[i] += x);
    for i in 0..N {
        assert!((sum[i] - r[i]).abs() < 1e-11);
    }
}
