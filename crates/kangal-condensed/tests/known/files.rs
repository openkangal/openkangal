// SPDX-License-Identifier: AGPL-3.0-or-later
//! The state form of two masses, and matrices through a file.

use crate::assert_near;
use kangal_condensed::{
    damping, matrix_text, read_matrix, read_pair, table_text, Bending, CondenseError, Full, Place,
    StateForm, Stored,
};

/// Masses of 1 and 2 on springs of 2 (to the ground) and 1 (between them).
fn two() -> [Full; 3] {
    let k = Full {
        size: 2,
        values: vec![3.0, -1.0, -1.0, 1.0],
    };
    let m = Full {
        size: 2,
        values: vec![1.0, 0.0, 0.0, 2.0],
    };
    let c = Full::of(2, |i, j| 0.1 * k.at(i, j));
    [k, m, c]
}

#[test]
fn the_state_form_has_the_known_rows_and_answers() {
    let [k, m, c] = two();
    let form = StateForm::of(&k, &m, &c, &[0], &[1]).unwrap();
    assert_eq!(form.states, 4);
    assert_eq!(form.a[0], [0.0, 0.0, 1.0, 0.0]);
    for (row, want) in [(2, [-3.0, 1.0, -0.3, 0.1]), (3, [0.5, -0.5, 0.05, -0.05])] {
        for (got, want) in form.a[row].iter().zip(want) {
            assert_near(*got, want, 1e-14);
        }
    }
    // Way, speed and acceleration of the second for 1 N on the first.
    let still = form.answer(0.0, 0).unwrap();
    assert_eq!(still.len(), 3);
    assert_near(still[0].re, 0.5, 1e-13);
    assert_near(still[2].re, 0.0, 1e-13);
    let at = form.answer(1.0, 0).unwrap();
    assert_near(at[0].re, -0.331_147_40, 1e-8);
    assert_near(at[0].im, -0.000_217_15, 1e-8);
    // At 1 rad/s the acceleration is the way against it.
    assert_near(at[2].re, -at[0].re, 1e-13);
    assert!(StateForm::of(&k, &m, &c, &[2], &[1]).is_err());
}

#[test]
fn a_matrix_comes_back_bit_by_bit() {
    let m = Full::of(5, |i, j| {
        let (a, b) = (i.min(j) as f64, i.max(j) as f64);
        match i.abs_diff(j) {
            0 => 1e5 / 3.0 + a,
            1 => -((a + 1.0) / (b + 7.0)) * 1e-9,
            _ => 0.0,
        }
    });
    let text = matrix_text(&m, &["N, mm\nof a test".into()]);
    assert!(text.starts_with("%%MatrixMarket matrix coordinate real symmetric\n% N, mm\n% of"));
    assert!(text.contains("\n5 5 9\n"));
    assert_eq!(read_matrix(&text).unwrap(), m);
    let table = table_text(&[vec![1.0, 2.0], vec![3.0, 4.0]], 2, &[]);
    let numbers: Vec<f64> = table.lines().skip(2).map(|l| l.parse().unwrap()).collect();
    assert_eq!(numbers, [1.0, 3.0, 2.0, 4.0]);
}

#[test]
fn what_is_no_such_matrix_is_named() {
    let head = "%%MatrixMarket matrix coordinate real symmetric\n";
    let bad = |text: &str| match read_matrix(text) {
        Err(CondenseError::Unreadable(why)) => why,
        other => panic!("{other:?}"),
    };
    assert!(bad("1 1 1\n1 1 2.0").contains("first line"));
    assert!(bad(&format!("{head}2 3 1\n1 1 2.0")).contains("square"));
    assert!(bad(&format!("{head}2 2 2\n1 1 2.0")).contains("2 entries and has 1"));
    assert!(bad(&format!("{head}2 2 1\n1 2 2.0")).contains("line 3"));
    assert!(bad(&format!("{head}2 2 1\n1 1 nan")).contains("no number"));
}

#[test]
fn a_pair_is_judged_as_a_part() {
    let [k, m, _] = two();
    let text = |a: &Full| matrix_text(a, &[]);
    let read = read_pair(&text(&k), &text(&m), &[]).unwrap();
    assert_eq!(read, [k.clone(), m.clone()]);
    // It is held by its first spring: moved as a whole it pushes back.
    let whole = [vec![1.0, 1.0]];
    let why = read_pair(&text(&k), &text(&m), &whole).unwrap_err();
    assert!(why.to_string().contains("moves as a whole"), "{why}");
    let loose = Full {
        size: 2,
        values: vec![1.0, -1.0, -1.0, 1.0],
    };
    assert!(read_pair(&text(&loose), &text(&m), &whole).is_ok());
    let none = Full {
        size: 2,
        values: vec![1.0, 0.0, 0.0, -2.0],
    };
    assert!(read_pair(&text(&k), &text(&none), &[]).is_err());
    let general = "%%MatrixMarket matrix coordinate real general\n2 2 3\n1 1 1\n1 2 1\n2 2 1\n";
    let why = read_pair(general, &text(&m), &[]).unwrap_err();
    assert!(why.to_string().contains("not symmetric"), "{why}");
}

#[test]
fn a_whole_part_comes_back_from_its_text() {
    let n = 7;
    let some = |seed: f64| Full::of(n, |i, j| (seed + (i * j) as f64).sin() + (i + j) as f64);
    let square = |seed: f64| Full::of(2, |i, j| seed / (1.0 + (i + j) as f64));
    let nine = |seed: f64| std::array::from_fn(|k| seed / (k as f64 + 3.0));
    let place = Place {
        at: [1.0, -2.0, 1.0 / 3.0],
        ways: vec![[0.1, 0.2, 0.3], [0.4, 0.5, 0.6]],
        turns: vec![[1.1, 1.2, 1.3], [1.4, 1.5, 1.6]],
        nearer: vec![square(0.1), square(0.2), square(0.3)],
    };
    let mut part = Stored {
        places: vec![("Root of it".into(), [0.0, 0.1, 0.2])],
        stiffness: some(1.0),
        mass: some(2.0),
        damping: some(3.0),
        ratio: 0.01,
        bending: Some(Bending {
            mass: 0.7,
            centre: [1.0, 2.0, 3.0],
            inertia: [[4.0, 0.1, 0.2], [0.1, 5.0, 0.3], [0.2, 0.3, 6.0]],
            squares: vec![1e5, 1.0 / 7.0],
            slowed: 0,
            first: vec![nine(1.0), nine(2.0)],
            second: (0..4).map(|k| nine(k as f64)).collect(),
            pulls: (0..6).map(|k| square(k as f64)).collect(),
            places: vec![place],
            shapes: Vec::new(),
        }),
        state: None,
    };
    assert_eq!(Stored::read(&part.text()).unwrap(), part);
    // Without what stiffens it, and with a state form for others.
    let [k, m, c] = two();
    let state = StateForm::of(&k, &m, &c, &[0], &[1]).unwrap();
    let b = part.bending.as_mut().unwrap();
    b.pulls.clear();
    b.places[0].nearer.clear();
    let without = part.clone();
    part.state = Some(state);
    assert!(part.text().contains("% name: state A"));
    assert_eq!(Stored::read(&part.text()).unwrap(), without);
    assert!(Stored::read("something else").is_err());
}

/// Every motion alone feels its own damping, and none of the others.
#[test]
fn all_motions_are_slowed_alike() {
    let [k, m, _] = two();
    let c = damping(&k, &m, 0.02).unwrap();
    let (squares, vectors) = kangal_condensed::swings(&k, &m).unwrap();
    for (i, x) in vectors.iter().enumerate() {
        for (j, y) in vectors.iter().enumerate() {
            let got: f64 = c.times(x).iter().zip(y).map(|(a, b)| a * b).sum();
            let want = if i == j {
                0.04 * squares[i].sqrt()
            } else {
                0.0
            };
            assert_near(got, want, 1e-13);
        }
    }
    assert!(damping(&k, &m, -1.0).is_err());
}
