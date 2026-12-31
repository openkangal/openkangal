// SPDX-License-Identifier: AGPL-3.0-or-later
//! Patterns without end against closed formulas and exact sums. Lengths are
//! in wave lengths.

mod common;

use common::{close, faces, grid, model, near, steps};
use kangal_waves::cell::{Cell, Comes, Field, Order, Passed, Pattern};
use kangal_waves::{c64, Fill, Medium, Metal, Wall, WallKind, WaveMesh, WaveModel, WaveOptions};
use std::f64::consts::TAU;

/// All waves that leave, for one that comes, as shares.
fn sum(passed: &Passed, from: usize) -> f64 {
    let all = 0..passed.orders.len();
    all.map(|to| passed.share(to, from)).sum()
}

fn open(mesh: &WaveMesh, fills: Vec<Fill>) -> WaveModel<'_> {
    WaveModel {
        fills,
        ..model(mesh, WallKind::Mirror)
    }
}

fn from_above(degrees: f64, turn: f64) -> Comes {
    Comes {
        end: 1,
        tilt: degrees.to_radians(),
        turn: turn.to_radians(),
    }
}

/// Between two heights, both ends open.
fn cell(sides: [f64; 2], ends: [f64; 2], clear: f64) -> Cell {
    Cell {
        low: [0.0; 2],
        sides,
        shift: 0.0,
        ends,
        open: [true; 2],
        clear: [clear; 2],
    }
}

/// A slab of permittivity 4, 0.2 thick, with nothing on either side of it.
fn slab(count: usize, shift: f64, most: f64) {
    let xs = steps(0.0, 0.4, count);
    let mut zs = steps(-0.3, -0.1, 3);
    zs.extend(&steps(-0.1, 0.1, 4)[1..]);
    zs.extend(&steps(0.1, 0.3, 3)[1..]);
    let mesh = grid(&xs, &xs, &zs, |p| u32::from(p[2].abs() < 0.1));
    let fills = vec![
        Fill::Wave(Medium::EMPTY),
        Fill::Wave(Medium::insulator(4.0, 0.0)),
    ];
    let model = open(&mesh, fills);
    let cell = Cell {
        shift,
        ..cell([0.4; 2], [-0.3, 0.3], 0.2)
    };
    let pattern = Pattern::new(&model, cell, WaveOptions::default()).unwrap();
    let passed = pattern.at(TAU, &from_above(40.0, 25.0)).unwrap();
    let wanted = [
        (Field::Across, [-0.469342, 0.342168], [-0.479547, -0.657780]),
        (Field::Within, [-0.237880, 0.223123], [-0.646713, -0.689487]),
    ];
    for (field, r, t) in wanted {
        let from = passed.main(1, field).unwrap();
        let through = passed.main(0, field).unwrap();
        for (to, wanted) in [(from, r), (through, t)] {
            let found = passed.at_faces(to, from, [0.2; 2]);
            let off = (found - c64::new(wanted[0], wanted[1])).norm();
            assert!(
                off < most,
                "shift {shift}, {field:?}: {found} is not {wanted:?}"
            );
        }
        assert!((sum(&passed, from) - 1.0).abs() < 1e-6);
    }
}

#[test]
fn a_slab_at_an_angle() {
    slab(4, 0.0, 3e-3);
}

/// An even slab does not know where the cells lie: rows shifted by a whole
/// element, and by a part of one, where the meshes do not meet.
#[test]
fn rows_that_are_shifted() {
    slab(4, 0.1, 3e-3);
    slab(4, 0.13, 1e-2);
}

/// Bars of index 2 (0 to 0.4 of the period) in empty space, 0.5 deep, on
/// 1.5. Shares from coupled waves with 81 orders.
#[test]
fn a_grooved_plate_sends_waves_four_ways() {
    let mut xs = steps(0.0, 0.48, 5);
    xs.extend(&steps(0.48, 1.2, 7)[1..]);
    let mut zs = steps(-0.3, 0.0, 3);
    zs.extend(&steps(0.0, 0.5, 6)[1..]);
    zs.extend(&steps(0.5, 0.8, 3)[1..]);
    let mesh = grid(&xs, &[0.0, 0.1], &zs, |p| match p {
        [_, _, z] if z < 0.0 => 1,
        [x, _, z] if z < 0.5 && x < 0.48 => 2,
        _ => 0,
    });
    let of = |index: f64| Fill::Wave(Medium::insulator(index * index, 0.0));
    let model = open(&mesh, vec![of(1.0), of(1.5), of(2.0)]);
    let cell = cell([1.2, 0.1], [-0.3, 0.8], 0.3);
    let pattern = Pattern::new(&model, cell, WaveOptions::default()).unwrap();
    let passed = pattern.at(TAU, &from_above(10.0, 0.0)).unwrap();
    let wanted = [
        (Field::Across, [0.02001, 0.35637, 0.00978, 0.57656]),
        (Field::Within, [0.03139, 0.53760, 0.11528, 0.29498]),
    ];
    for (field, wanted) in wanted {
        let from = passed.main(1, field).unwrap();
        for ((end, p), wanted) in [(1, 0), (0, -1), (0, 0), (0, 1)].into_iter().zip(wanted) {
            let is = |o: &Order| o.end == end && o.number == [p, 0] && o.field == field;
            let to = passed.orders.iter().position(is).unwrap();
            let found = passed.share(to, from);
            assert!((found - wanted).abs() < 5e-3, "{field:?} {p}: {found}");
        }
        assert!((sum(&passed, from) - 1.0).abs() < 1e-6);
    }
}

/// Places that crowd at both ends of a way.
fn crowded(from: f64, to: f64, count: usize) -> Vec<f64> {
    let at = |i: usize| 0.5 - 0.5 * (0.5 * TAU * i as f64 / count as f64).cos();
    (0..=count).map(|i| from + (to - from) * at(i)).collect()
}

/// Strips of metal without a thickness, 0.3 wide, every 0.6, straight on:
/// the exact sum over what flows in them.
#[test]
fn thin_strips_of_metal() {
    let mut xs = crowded(0.0, 0.3, 8);
    xs.extend(&crowded(0.3, 0.6, 8)[1..]);
    let half = [0.0, 0.01, 0.04, 0.09, 0.18, 0.3];
    let below = half[1..].iter().rev().map(|z| -z);
    let zs: Vec<f64> = below.chain(half).collect();
    let mesh = grid(&xs, &[0.0, 0.06], &zs, |_| 0);
    let strip = faces(&mesh, |p| near(p[2], 0.0) && p[0] < 0.3 + 1e-9);
    let model = WaveModel {
        walls: vec![Wall {
            faces: strip,
            kind: WallKind::Metal(Metal::Perfect),
        }],
        ..model(&mesh, WallKind::Mirror)
    };
    let cell = cell([0.6, 0.06], [-0.3, 0.3], 0.3);
    let pattern = Pattern::new(&model, cell, WaveOptions::default()).unwrap();
    let passed = pattern.at(TAU, &from_above(0.0, 0.0)).unwrap();
    // Straight on, the field across the way points along Y: along the strips.
    let wanted = [
        (Field::Across, [0.19366, 0.39516]),
        (Field::Within, [0.80634, -0.39517]),
    ];
    for (field, wanted) in wanted {
        let from = passed.main(1, field).unwrap();
        let found = passed.at_faces(passed.main(0, field).unwrap(), from, [0.3; 2]);
        let off = (found - c64::new(wanted[0], wanted[1])).norm();
        assert!(off < 1.5e-2, "{field:?}: {found} is not {wanted:?}");
        assert!((sum(&passed, from) - 1.0).abs() < 1e-6);
    }
}

/// What a slab with a loss takes is what is not seen to leave.
#[test]
fn what_is_missing_stays_in_the_material() {
    let xs = steps(0.0, 0.3, 2);
    let zs = steps(-0.3, 0.3, 9);
    let mesh = grid(&xs, &xs, &zs, |p| u32::from(p[2].abs() < 0.1));
    let fills = vec![
        Fill::Wave(Medium::EMPTY),
        Fill::Wave(Medium::insulator(3.0, 0.2)),
    ];
    let model = open(&mesh, fills);
    let cell = cell([0.3; 2], [-0.3, 0.3], 0.2);
    let pattern = Pattern::new(&model, cell, WaveOptions::default()).unwrap();
    let passed = pattern.at(TAU, &from_above(30.0, 0.0)).unwrap();
    let from = passed.main(1, Field::Within).unwrap();
    let strength = c64::new(passed.strength(from, 2.0), 0.0);
    let x = pattern.field(&passed, &[(from, strength)]);
    let lost = pattern.waves().losses(&x, TAU).total();
    close(lost, 2.0 * (1.0 - sum(&passed, from)), 1e-5);
}

/// A plane of metal behind: all comes back.
#[test]
fn a_shut_end_sends_all_back() {
    let xs = steps(0.0, 0.3, 2);
    let mesh = grid(&xs, &xs, &steps(0.0, 0.3, 4), |_| 0);
    let model = WaveModel {
        walls: vec![Wall {
            faces: faces(&mesh, |p| near(p[2], 0.0)),
            kind: WallKind::Metal(Metal::Perfect),
        }],
        ..model(&mesh, WallKind::Mirror)
    };
    let cell = Cell {
        open: [false, true],
        ..cell([0.3; 2], [0.0, 0.3], 0.3)
    };
    let pattern = Pattern::new(&model, cell, WaveOptions::default()).unwrap();
    let passed = pattern.at(TAU, &from_above(20.0, 50.0)).unwrap();
    for field in [Field::Across, Field::Within] {
        let from = passed.main(1, field).unwrap();
        let back = passed.at_faces(from, from, [0.0, 0.3]);
        assert!((back + c64::new(1.0, 0.0)).norm() < 5e-3, "{back}");
        assert!((sum(&passed, from) - 1.0).abs() < 1e-6);
    }
}

/// Metal at the far side only does not go on.
#[test]
fn a_pattern_that_does_not_go_on_is_refused() {
    let xs = steps(0.0, 0.4, 2);
    let mesh = grid(&xs, &xs, &steps(-0.2, 0.2, 4), |_| 0);
    let model = WaveModel {
        walls: vec![Wall {
            faces: faces(&mesh, |p| near(p[0], 0.4) && p[2].abs() < 0.1 + 1e-9),
            kind: WallKind::Metal(Metal::Perfect),
        }],
        ..model(&mesh, WallKind::Mirror)
    };
    let cell = cell([0.4; 2], [-0.2, 0.2], 0.1);
    let made = Pattern::new(&model, cell, WaveOptions::default());
    assert!(made.err().unwrap().to_string().contains("does not go on"));
}
