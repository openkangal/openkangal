// SPDX-License-Identifier: AGPL-3.0-or-later
//! Joined matrices against ones worked out by hand, and a round wire, whose
//! impedance is known, as a ladder.

use super::*;
use kangal_linsolve::c64;

fn real(rows: &[&[f64]]) -> Matrix {
    let row = |r: &&[f64]| r.iter().map(|v| c64::new(*v, 0.0)).collect();
    rows.iter().map(row).collect()
}

#[track_caller]
fn same(a: &Matrix, b: &Matrix) {
    assert_eq!(a.len(), b.len());
    for (a, b) in a.iter().flatten().zip(b.iter().flatten()) {
        assert!((*a - *b).norm_sqr().sqrt() < 1e-9, "{a:?} is not {b:?}");
    }
}

const fn alone(circuit: u32) -> Carries {
    Carries::In {
        circuit,
        back: false,
        beside: 0,
    }
}

fn three() -> Matrix {
    real(&[&[10.0, 6.0, 3.0], &[6.0, 12.0, 4.0], &[3.0, 4.0, 9.0]])
}

#[test]
fn out_through_one_and_back_through_the_other() {
    let back = Carries::In {
        circuit: 1,
        back: true,
        beside: 0,
    };
    let r = join_currents(&three(), &[alone(1), back, Carries::Open]).unwrap();
    same(&r.matrix, &real(&[&[10.0]]));
    assert_eq!((r.numbers, r.closes), (vec![1], vec![true]));
    let r = join_currents(&three(), &[alone(4), Carries::Open, alone(2)]).unwrap();
    same(&r.matrix, &real(&[&[9.0, 3.0], &[3.0, 10.0]]));
    assert_eq!((r.numbers, r.closes), (vec![2, 4], vec![false; 2]));
}

#[test]
fn side_by_side_and_shorted() {
    let pair = Carries::In {
        circuit: 1,
        back: false,
        beside: 7,
    };
    let r = join_currents(&three(), &[pair, pair, alone(2)]).unwrap();
    same(&r.matrix, &real(&[&[8.4, 3.4], &[3.4, 8.9]]));
    let r = join_currents(&three(), &[alone(1), alone(2), Carries::Shorted]).unwrap();
    let third = 1.0 / 3.0;
    let shorted = [[9.0, 5.0 - third], [5.0 - third, 10.0 + 2.0 * third / 3.0]];
    same(&r.matrix, &real(&[&shorted[0], &shorted[1]]));
    // One of a pair goes the other way.
    let other = Carries::In {
        circuit: 1,
        back: true,
        beside: 7,
    };
    let bad = join_currents(&three(), &[pair, other, alone(2)]);
    assert_eq!(bad, Err(JoinError::NotBeside(0, 1)));
    let none = join_currents(&three(), &[Carries::Open; 3]);
    assert_eq!(none, Err(JoinError::Nothing));
}

/// A shield whose resistance is far above its inductance does nothing.
#[test]
fn a_shield_does_nothing_at_rest() {
    let mut z = real(&[&[1.0, 0.0], &[0.0, 1.0]]);
    let at = |f: f64, z: &mut Matrix| {
        for (i, l) in [[4.0, 3.0], [3.0, 3.0]].iter().enumerate() {
            for (j, l) in l.iter().enumerate() {
                z[i][j] = c64::new(f64::from(u8::from(i == j)), f * l);
            }
        }
        join_currents(z, &[alone(1), Carries::Shorted])
            .unwrap()
            .matrix[0][0]
    };
    let slow = at(1e-6, &mut z);
    assert!((slow.im / 1e-6 - 4.0).abs() < 1e-9 && (slow.re - 1.0).abs() < 1e-9);
    // Fast, all flux that reaches the shield is gone.
    let fast = at(1e6, &mut z);
    assert!((fast.im / 1e6 - 1.0).abs() < 1e-9);
}

#[test]
fn capacitances_with_a_third_one_floating_or_grounded() {
    let c = real(&[&[5.0, -2.0, -1.0], &[-2.0, 6.0, -1.5], &[-1.0, -1.5, 4.0]]);
    let two = |third| join_voltages(&c, &[Holds::Joined(1), Holds::Joined(2), third]).unwrap();
    same(
        &two(Holds::Floating).matrix,
        &real(&[&[4.75, -2.375], &[-2.375, 5.4375]]),
    );
    same(
        &two(Holds::Grounded).matrix,
        &real(&[&[5.0, -2.0], &[-2.0, 6.0]]),
    );
    same(
        &two(Holds::Joined(1)).matrix,
        &real(&[&[7.0, -3.5], &[-3.5, 6.0]]),
    );
}

/// `Z / R0 = z J0(z) / (2 J1(z))`, `z = (1 - j) x`, for a radius of `x` skins
/// (the other sign of `j` than the usual one, so the conjugate is taken by
/// the choice of `z`).
fn round_wire(x: f64) -> c64 {
    let z = c64::new(x, -x);
    let one = |v: f64| c64::new(v, 0.0);
    let by = z * z * -0.25;
    let (mut a, mut b) = (one(1.0), one(0.5));
    let (mut j0, mut j1) = (a, b);
    for n in 1..60 {
        let n = f64::from(n);
        a = a * by / (n * n);
        b = b * by / (n * (n + 1.0));
        j0 += a;
        j1 += b;
    }
    // J1 = z j1.
    j0 / (j1 * 2.0)
}

#[test]
fn a_round_wire_is_a_ladder() {
    let known = [
        (1.0, 1.020_492, 0.247_442),
        (2.0, 1.264_643, 0.870_483),
        (4.0, 2.273_801, 1.970_992),
    ];
    for (x, re, im) in known {
        let z = round_wire(x);
        assert!((z.re - re).abs() < 1e-6 && (z.im - im).abs() < 1e-6);
    }
    // x = 1 at 1 kHz; three points in each power of ten.
    let mut z = vec![(0.0, c64::new(1.0, 0.0))];
    z.extend((0..=12).map(|i| {
        let f = 10f64.powf(f64::from(i) / 3.0);
        (f * 10.0, round_wire((f / 100.0).sqrt()))
    }));
    let fit = Ladder::fit(&z).unwrap();
    assert!(fit.off < 0.02, "{}", fit.off);
    assert!(fit.resistance > 0.98 && fit.inductance >= 0.0);
    assert!((fit.at(0.0).re - fit.resistance).abs() < 1e-12);
    // Between two of the points as well.
    let between = round_wire(4.0);
    let off = (fit.at(16_000.0) - between).norm_sqr().sqrt();
    assert!(off < 0.03 * between.norm_sqr().sqrt(), "{off}");
    assert_eq!(Ladder::fit(&z[..2]), None);
}

#[test]
fn the_file_couples_every_pair_and_can_give_out_nothing() {
    let plain = |inductance| Ladder {
        resistance: 0.001,
        inductance,
        steps: Vec::new(),
        off: 0.0,
    };
    let names = ["Go".to_owned(), "Other\nline".to_owned()];
    let mut mutual = vec![vec![4e-8, 3e-8], vec![3e-8, 9e-8]];
    let ladders = [plain(4e-8), plain(9e-8)];
    let c = real(&[&[5e-12, -2e-12], &[-2e-12, 2e-12]]);
    let write = |mutual: &[Vec<f64>]| {
        let currents = Currents {
            names: &names,
            ladders: &ladders,
            mutual,
        };
        let voltages = Voltages {
            names: &names,
            capacitance: &c,
        };
        circuit_text("Bars", &[], Some(&currents), Some(&voltages))
    };
    let text = write(&mutual).unwrap();
    let has = |line: &str| assert!(text.lines().any(|l| l == line), "{line} in\n{text}");
    has("* Bars");
    has("* in2 to out2: Other line");
    has("L1 in1 n1_1 4.000000000e-8");
    has("R1 n1_1 out1 1.000000000e-3");
    has("K1_2 L1 L2 0.500000000");
    has("C1_2 p1 p2 2.000000000e-12");
    has("C1 p1 ground 3.000000000e-12");
    // The second one has nothing to the ground.
    assert!(!text.contains("C2 p2"));
    mutual[0][1] = 7e-8;
    mutual[1][0] = 7e-8;
    assert_eq!(write(&mutual), Err(FileError::NotPassive));
}
