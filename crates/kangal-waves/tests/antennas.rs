// SPDX-License-Identifier: AGPL-3.0-or-later
//! Antennas with known values: a half-wave dipole, and a patch of a book.

mod common;

use common::{close, faces, grid, model, near};
use kangal_waves::far::{pattern, Mirror};
use kangal_waves::{
    c64, wave_number, Fill, Medium, Metal, Open, Port, PortKind, Wall, WallKind, WaveOptions, Waves,
};
use std::f64::consts::PI;

const PERFECT: WallKind = WallKind::Metal(Metal::Perfect);

fn mirror(axis: usize, metal: bool) -> Mirror {
    Mirror {
        axis,
        at: 0.0,
        side: 1.0,
        metal,
    }
}

/// A quarter of the upper half of a flat strip of 2 x 47 mm in the plane X-Z,
/// on a mirror for what is below. A strip is as thick as a wire with a
/// quarter of its width as radius; a wire of half a wave has 73 ohm and a
/// gain of 1.64 (C. A. Balanis, Antenna Theory, 3rd ed., section 4.6), and in
/// tune, a little shorter, some ohm less.
#[test]
fn a_dipole_of_half_a_wave() {
    let across = [0.0, 1.0, 3.0, 7.0, 14.0, 24.0, 35.0, 46.0, 58.0, 70.0];
    let up = [
        0.0, 1.5, 5.0, 11.0, 17.0, 21.5, 23.5, 26.0, 32.0, 41.0, 51.0, 60.0, 70.0,
    ];
    let mesh = grid(&across, &across, &up, |_| 0);
    let mut model = model(&mesh, WallKind::Absorbing);
    let on = |axis: usize| faces(&mesh, |p| near(p[axis], 0.0));
    let strip = |from: f64, to: f64| {
        faces(&mesh, |p| {
            near(p[1], 0.0) && p[0] < 1.0 + 1e-6 && p[2] > from - 1e-6 && p[2] < to + 1e-6
        })
    };
    model.walls = vec![
        Wall {
            faces: on(0),
            kind: WallKind::Mirror,
        },
        Wall {
            faces: on(1),
            kind: WallKind::Mirror,
        },
        Wall {
            faces: on(2),
            kind: PERFECT,
        },
        Wall {
            faces: strip(1.5, 23.5),
            kind: PERFECT,
        },
    ];
    model.ports = vec![Port {
        name: "Gap".into(),
        faces: strip(0.0, 1.5),
        kind: PortKind::Gap { resistance: 100.0 },
    }];
    model.open = Some(Open {
        centre: [0.0; 3],
        inner: 41.0,
        outer: 70.0,
        free: [true; 3],
    });
    let mut waves = Waves::new(&model, WaveOptions::default()).unwrap();
    // Twice the voltage and four times the current.
    let mut at = |k: f64| {
        let a = waves.at(k).unwrap();
        let z = c64::new(0.5, 0.0) / a.scattering.input_admittance(0);
        (z, a)
    };
    let (mut lo, mut hi) = (0.050, 0.072);
    assert!(at(lo).0.im < 0.0 && at(hi).0.im > 0.0);
    for _ in 0..8 {
        let m = 0.5 * (lo + hi);
        if at(m).0.im < 0.0 {
            lo = m;
        } else {
            hi = m;
        }
    }
    let (z, answer) = at(lo);
    assert!(z.re > 62.0 && z.re < 76.0, "{z}");
    let part = 47.0 * lo / (2.0 * PI);
    assert!(part > 0.45 && part < 0.50, "{part}");

    let field = answer.driven(0, 1.0);
    let mirrors = [mirror(0, false), mirror(1, false), mirror(2, true)];
    let far = waves.far_field(&field, lo, &mirrors).unwrap();
    let went_in = 1.0 - answer.scattering.comes_out(0);
    close(far.power, went_in, 3e-2);
    let p = pattern(&far, 36);
    close(p.power, went_in, 3e-2);
    // All eight parts send into the one that is looked at.
    close(p.over_even(8.0 * p.power), 1.64, 3e-2);
    assert!((p.peak[0] - 0.5 * PI).abs() < 0.1);
}

/// A patch of 11.86 x 9.06 mm on 1.588 mm of permittivity 2.2, made for
/// 10 GHz: about 228 ohm at its edge (Balanis, 3rd ed., examples 14.1 and
/// 14.2). Half of it, on a board that ends.
#[test]
#[cfg_attr(not(feature = "slow-tests"), ignore = "takes minutes")]
fn a_patch_of_a_book() {
    let (width, length, height) = (11.86, 9.06, 1.588);
    let (left, right) = (-0.5 * length, 0.5 * length);
    let xs = [
        -22.0, -16.5, -13.0, -10.0, -7.6, -5.6, left, -3.6, -1.6, 0.6, 2.8, right, 5.6, 7.6, 10.0,
        13.0, 16.5, 22.0,
    ];
    let half = 0.5 * width;
    let ys = [0.0, 0.6, 2.4, 4.6, half, 7.0, 8.5, 10.5, 14.0, 18.0, 22.0];
    let zs = [0.0, 0.5 * height, height, 2.4, 4.0, 7.0, 11.0, 16.0, 22.0];
    let board = |p: [f64; 3]| p[2] < height && p[0].abs() < 10.0 && p[1] < 10.5;
    let mesh = grid(&xs, &ys, &zs, |p| u32::from(board(p)));
    let mut model = model(&mesh, WallKind::Absorbing);
    model.fills.push(Fill::Wave(Medium::insulator(2.2, 0.0)));
    let patch = faces(&mesh, |p| {
        near(p[2], height) && p[0] > left - 1e-6 && p[0] < right + 1e-6 && p[1] < half + 1e-6
    });
    model.walls = vec![
        Wall {
            faces: faces(&mesh, |p| near(p[1], 0.0)),
            kind: WallKind::Mirror,
        },
        Wall {
            faces: faces(&mesh, |p| near(p[2], 0.0)),
            kind: PERFECT,
        },
        Wall {
            faces: patch,
            kind: PERFECT,
        },
    ];
    let feed = faces(&mesh, |p| {
        near(p[0], left) && p[1] < 0.6 + 1e-6 && p[2] < height + 1e-6
    });
    model.ports = vec![Port {
        name: "Feed".into(),
        faces: feed,
        kind: PortKind::Gap { resistance: 400.0 },
    }];
    model.open = Some(Open {
        centre: [0.0; 3],
        inner: 16.0,
        outer: 22.0,
        free: [true; 3],
    });
    let numbers: Vec<f64> = (0..=40)
        .map(|i| wave_number(8.5e9 + 0.075e9 * f64::from(i)))
        .collect();
    let mut waves = Waves::new(&model, WaveOptions::default()).unwrap();
    let sweep = waves.sweep(&numbers, 1e-3, &mut |_| true).unwrap();
    // In tune the resistance is largest. The half carries half the current.
    let resistance = |i: &usize| {
        let y = sweep.points[*i].scattering.input_admittance(0);
        0.5 * (c64::new(1.0, 0.0) / y).re
    };
    let best = (0..numbers.len())
        .max_by(|a, b| resistance(a).total_cmp(&resistance(b)))
        .unwrap();
    let hertz = kangal_waves::frequency(numbers[best]);
    assert!((hertz / 10e9 - 1.0).abs() < 0.05, "{hertz}");
    let r = resistance(&best);
    assert!(r > 160.0 && r < 320.0, "{r}");
    // It sends upwards, by about 7 dB over even.
    let a = waves.at(numbers[best]).unwrap();
    let mirrors = [mirror(1, false), mirror(2, true)];
    let far = waves
        .far_field(&a.driven(0, 1.0), numbers[best], &mirrors)
        .unwrap();
    let p = pattern(&far, 36);
    let gain = 10.0 * p.over_even(2.0 * p.power).log10();
    assert!(p.peak[0] < 0.5 && gain > 5.5 && gain < 8.5, "{gain}");
}
