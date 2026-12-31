// SPDX-License-Identifier: AGPL-3.0-or-later
//! Resonances of boxes and cylinders, known in closed form (D. M. Pozar,
//! Microwave Engineering, 4th ed., sections 6.3 and 6.4).

mod common;

use common::{bend, close, faces, grid, model, near, steps};
use kangal_waves::{Fill, Medium, Metal, Wall, WallKind, WaveOptions, Waves, Z0};
use std::f64::consts::PI;

const PERFECT: WallKind = WallKind::Metal(Metal::Perfect);

/// The wave numbers of a box of metal: `k² = (mπ/a)² + (nπ/b)² + (pπ/d)²`
/// with at most one of the three 0, and twice when none is.
fn of_box([a, b, d]: [f64; 3], count: usize) -> Vec<f64> {
    let mut all = Vec::new();
    for m in 0..8 {
        for n in 0..8 {
            for p in 0..8 {
                let zeros = [m, n, p].iter().filter(|i| **i == 0).count();
                let k = [(m, a), (n, b), (p, d)].map(|(i, l)| (f64::from(i) * PI / l).powi(2));
                let k = k.iter().sum::<f64>().sqrt();
                match zeros {
                    0 => all.extend([k, k]),
                    1 => all.push(k),
                    _ => {}
                }
            }
        }
    }
    all.sort_by(f64::total_cmp);
    all.truncate(count);
    all
}

const SIZE: [f64; 3] = [40.0, 20.0, 30.0];

fn cells(n: [usize; 3]) -> [Vec<f64>; 3] {
    [0, 1, 2].map(|k| steps(0.0, SIZE[k], n[k]))
}

/// All of them, each as often as it is, and none that is not.
#[test]
fn a_box_has_its_resonances_and_no_false_ones() {
    let [x, y, z] = cells([6, 3, 5]);
    let mesh = grid(&x, &y, &z, |_| 0);
    for (second_order, part) in [(true, 3e-3), (false, 1e-1)] {
        let model = model(&mesh, PERFECT);
        let options = WaveOptions {
            second_order,
            ..WaveOptions::default()
        };
        let found = Waves::closed(&model, options)
            .unwrap()
            .resonances(8)
            .unwrap();
        assert_eq!(found.len(), 8);
        for (r, wanted) in found.iter().zip(of_box(SIZE, 8)) {
            close(r.wave_number, wanted, part);
            assert_eq!(r.quality(), None);
        }
    }
}

/// `Q` of the lowest one with walls of copper, and with a filling that loses.
#[test]
fn a_box_loses_what_the_formulas_say() {
    let [a, b, d] = SIZE;
    // The current in the walls is the change of the field: a step less exact
    // than the resonance, 3 % too large in cells of twice this size.
    let [x, y, z] = cells([12, 6, 10]);
    let mesh = grid(&x, &y, &z, |_| 0);
    let copper = Metal::smooth(1.72e-5);
    let mut model = model(&mesh, WallKind::Metal(copper));
    model.fills = vec![Fill::Wave(Medium::insulator(2.25, 4e-4))];
    let waves = Waves::closed(&model, WaveOptions::default()).unwrap();
    let r = &waves.resonances(1).unwrap()[0];
    let k0 = (1.0 / (a * a) + 1.0 / (d * d)).sqrt() * PI / 1.5;
    close(r.wave_number, k0, 2e-3);
    close(r.quality_of_fill().unwrap(), 2500.0, 1e-6);
    let (k, eta) = (1.5 * k0, Z0 / 1.5);
    let (a3, d3) = (a.powi(3), d.powi(3));
    let walls = (k * a * d).powi(3) * b * eta
        / (2.0 * PI * PI * copper.surface_resistance(k0))
        / (2.0 * a3 * b + 2.0 * b * d3 + a3 * d + a * d3);
    close(r.quality_of_walls().unwrap(), walls, 1e-2);
    let both = 1.0 / (1.0 / walls + 1.0 / 2500.0);
    close(r.quality().unwrap(), both, 1e-2);
    // A mirror in the middle of the box keeps this one.
    let half = grid(&steps(0.0, 0.5 * a, 3), &y, &z, |_| 0);
    let mut one = common::model(&half, PERFECT);
    let faces = faces(&half, |p| near(p[0], 0.5 * a));
    one.walls = vec![Wall {
        faces,
        kind: WallKind::Mirror,
    }];
    let r = &Waves::closed(&one, WaveOptions::default())
        .unwrap()
        .resonances(1)
        .unwrap()[0];
    close(r.wave_number, 1.5 * k0, 2e-3);
}

/// A half box filled with a material: `tan` equation of the two halves along
/// the long side for the lowest one, `n k1 cot(k1 a1) = -k2 cot(k2 a2)`.
#[test]
fn two_materials_share_a_resonance() {
    let [a, _, d] = SIZE;
    let [x, y, z] = cells([8, 2, 5]);
    let mesh = grid(&x, &y, &z, |p| u32::from(p[0] > 0.5 * a));
    let mut model = model(&mesh, PERFECT);
    model.fills.push(Fill::Wave(Medium::insulator(4.0, 0.0)));
    let found = Waves::closed(&model, WaveOptions::default())
        .unwrap()
        .resonances(1)
        .unwrap();
    // E along Y: sine in both halves, value and slope the same between them.
    let off = |k: f64| {
        let across = |e: f64| e * k * k - (PI / d).powi(2);
        // `sin(q l)` and `q cos(q l)`, over `q`, also where q² is below 0.
        let of = |q2: f64| {
            let (q, l) = (q2.abs().sqrt(), 0.5 * a);
            match q2 > 0.0 {
                true => ((q * l).sin() / q, (q * l).cos()),
                false => ((q * l).sinh() / q, (q * l).cosh()),
            }
        };
        let ((s1, c1), (s2, c2)) = (of(across(1.0)), of(across(4.0)));
        s1 * c2 + s2 * c1
    };
    let (mut lo, mut hi) = (0.5 * PI / d * 1.001, 0.1);
    assert!(off(lo) * off(hi) < 0.0);
    for _ in 0..80 {
        let m = 0.5 * (lo + hi);
        if off(lo) * off(m) > 0.0 {
            lo = m;
        } else {
            hi = m;
        }
    }
    close(found[0].wave_number, lo, 3e-3);
}

/// The lowest resonance of a flat cylinder: `J0(k R) = 0`, `k R = 2.4048`.
#[test]
fn a_cylinder_rings_as_a_drum() {
    let radius = 25.0;
    let cells = steps(-1.0, 1.0, 10);
    let mut mesh = grid(&cells, &cells, &[0.0, 10.0], |_| 0);
    bend(&mut mesh, |[x, y, z]| {
        // A square made round.
        let to = |a: f64, b: f64| radius * a * (1.0 - 0.5 * b * b).sqrt();
        [to(x, y), to(y, x), z]
    });
    let model = model(&mesh, PERFECT);
    let found = Waves::closed(&model, WaveOptions::default())
        .unwrap()
        .resonances(3)
        .unwrap();
    // The walls are flat pieces: the space is a little small.
    close(found[0].wave_number, 2.404_826 / radius, 1e-2);
    // The next two are equal: `J1`, 3.8317.
    close(found[1].wave_number, 3.831_706 / radius, 1e-2);
    close(found[2].wave_number, 3.831_706 / radius, 1e-2);
}

/// Between two separate pieces of metal a charge at rest has a field too: it
/// is no resonance. A line of length L, shorted by nothing: mirrors at both
/// ends, `k = π/L`.
#[test]
fn a_field_at_rest_is_no_resonance() {
    let mesh = grid(
        &steps(0.0, 6.0, 1),
        &steps(0.0, 4.0, 1),
        &steps(0.0, 50.0, 8),
        |_| 0,
    );
    let mut model = model(&mesh, WallKind::Mirror);
    for at in [0.0, 4.0] {
        let faces = faces(&mesh, |p| near(p[1], at));
        model.walls.push(Wall {
            faces,
            kind: PERFECT,
        });
    }
    let found = Waves::closed(&model, WaveOptions::default())
        .unwrap()
        .resonances(2)
        .unwrap();
    close(found[0].wave_number, PI / 50.0, 1e-3);
    close(found[1].wave_number, 2.0 * PI / 50.0, 3e-3);
}
