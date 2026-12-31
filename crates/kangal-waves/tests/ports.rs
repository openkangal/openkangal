// SPDX-License-Identifier: AGPL-3.0-or-later
//! What goes through guides and lines, against the theory of lines (D. M.
//! Pozar, Microwave Engineering, 4th ed., chapters 2 to 4).

mod common;

use common::{bend, close, faces, grid, model, near, steps};
use kangal_waves::{
    c64, Answer, Fill, Matrix, Medium, Metal, Port, PortKind, Wall, WallKind, WaveMesh, WaveModel,
    WaveOptions, Waves, J, Z0,
};
use std::f64::consts::{FRAC_PI_2, PI, TAU};

const PERFECT: WallKind = WallKind::Metal(Metal::Perfect);
const ONE: c64 = c64 { re: 1.0, im: 0.0 };
/// A guide for 8 to 12 GHz, mm.
const WIDE: f64 = 22.86;
const HIGH: f64 = 10.16;

fn port(name: &str, faces: Vec<[u32; 3]>, kind: PortKind) -> Port {
    Port {
        name: name.into(),
        faces,
        kind,
    }
}

fn guide(modes: usize) -> PortKind {
    PortKind::Guide { modes, refer: None }
}

/// The parameters of a piece of line between two ends of impedance `z0`.
fn line(z: c64, turned: c64, z0: c64) -> Matrix {
    // cos and j sin of a complex angle.
    let (c, s) = ((J * turned).cosh(), (J * turned).sinh());
    let (z, over) = (z / z0, z0 / z);
    let all = c * 2.0 + s * (z + over);
    Matrix::of(2, |i, j| match i == j {
        true => s * (z - over) / all,
        false => ONE * 2.0 / all,
    })
}

fn along(mesh: &WaveMesh, length: f64, kind: PortKind) -> Vec<Port> {
    let at = |z: f64| faces(mesh, |p| near(p[2], z));
    vec![port("in", at(0.0), kind), port("out", at(length), kind)]
}

fn solved(model: &WaveModel, k: f64) -> Answer {
    Waves::new(model, WaveOptions::default())
        .unwrap()
        .at(k)
        .unwrap()
}

#[test]
fn the_modes_of_a_guide_start_where_they_should() {
    let mesh = grid(
        &steps(0.0, WIDE, 6),
        &steps(0.0, HIGH, 3),
        &[0.0, 5.0],
        |_| 0,
    );
    let mut model = model(&mesh, PERFECT);
    model.ports = along(&mesh, 5.0, guide(5));
    let waves = Waves::new(&model, WaveOptions::default()).unwrap();
    let k = 0.2;
    let modes: Vec<_> = waves.modes(k).unwrap().into_iter().flatten().collect();
    assert_eq!(modes.len(), 10);
    let number = |m: f64, n: f64| PI * ((m / WIDE).powi(2) + (n / HIGH).powi(2)).sqrt();
    // The last two start together, one of each family.
    let wanted = [
        number(1.0, 0.0),
        number(2.0, 0.0),
        number(0.0, 1.0),
        number(1.0, 1.0),
        number(1.0, 1.0),
    ];
    for (m, w) in modes.iter().zip(wanted) {
        close(m.cut_off.unwrap(), w, 3e-3);
        assert_eq!((m.goes_through(), m.impedance()), (k > w, None));
    }
    let beta = modes[0].propagation.unwrap();
    close(beta.re, (k * k - wanted[0] * wanted[0]).sqrt(), 2e-3);
    // Those that start together are one with the electric and one with the
    // magnetic field along the way: below the start one sees a coil, the
    // other a capacitor.
    let signs = [modes[3].admittance.im, modes[4].admittance.im];
    assert!(signs[0] * signs[1] < 0.0, "{signs:?}");
}

/// A slab in a guide sends a part back.
#[test]
fn a_slab_in_a_guide() {
    let (length, from, to) = (30.0, 10.0, 16.0);
    let mesh = grid(
        &steps(0.0, WIDE, 5),
        &steps(0.0, HIGH, 2),
        &steps(0.0, length, 15),
        |p| u32::from(p[2] > from && p[2] < to),
    );
    let mut model = model(&mesh, PERFECT);
    let slab = Medium::insulator(2.55, 0.02);
    model.fills.push(Fill::Wave(slab));
    model.ports = along(&mesh, length, guide(1));
    let k = kangal_waves::wave_number(10e9);
    let a = solved(&model, k);
    let across = (PI / WIDE).powi(2);
    let empty = ONE * (k * k - across).sqrt();
    let filled = (slab.permittivity_at(k) * k * k - across).sqrt();
    // The impedance goes as one over the propagation.
    let part = line(empty / filled, filled * (to - from), ONE);
    let turn = |l: f64| (-J * empty * l).exp();
    let s = &a.scattering.s;
    let first = part.at(0, 0) * turn(2.0 * from);
    let last = part.at(1, 1) * turn(2.0 * (length - to));
    let through = part.at(1, 0) * turn(length - to + from);
    assert!((s.at(0, 0) - first).norm() < 1e-2, "{} {first}", s.at(0, 0));
    assert!((s.at(1, 1) - last).norm() < 1e-2);
    // The two ports may have their signs the other way round.
    let off = (s.at(1, 0) - through)
        .norm()
        .min((s.at(1, 0) + through).norm());
    assert!(off < 1e-2, "{} {through}", s.at(1, 0));
    assert!((s.at(1, 0) - s.at(0, 1)).norm() < 1e-9);
    // What is missing warms the slab.
    let waves = Waves::new(&model, WaveOptions::default()).unwrap();
    let losses = waves.losses(&a.driven(0, 1.0), k);
    close(losses.regions[1], 1.0 - a.scattering.comes_out(0), 1e-2);
    assert_eq!((losses.regions[0], losses.walls), (0.0, 0.0));
}

/// Half the width filled: `E'' + (k² ε(x) - β²) E = 0` across.
#[test]
fn a_guide_with_two_materials() {
    let half = 0.5 * WIDE;
    let mesh = grid(
        &steps(0.0, WIDE, 8),
        &steps(0.0, HIGH, 2),
        &[0.0, 5.0],
        |p| u32::from(p[0] > half),
    );
    let mut model = model(&mesh, PERFECT);
    model.fills.push(Fill::Wave(Medium::insulator(3.0, 0.0)));
    model.ports = along(&mesh, 5.0, guide(1));
    let waves = Waves::new(&model, WaveOptions::default()).unwrap();
    let k = 0.2;
    let modes = waves.modes(k).unwrap();
    let mode = modes[0].as_ref().unwrap();
    let off = |beta: f64| {
        let of = |q2: f64| {
            let q = q2.abs().sqrt();
            match q2 > 0.0 {
                true => ((q * half).sin() / q, (q * half).cos()),
                false => ((q * half).sinh() / q, (q * half).cosh()),
            }
        };
        let (s1, c1) = of(k * k - beta * beta);
        let (s2, c2) = of(3.0 * k * k - beta * beta);
        s1 * c2 + s2 * c1
    };
    // The largest solution: from above down to where the sign changes.
    let top = 3f64.sqrt() * k;
    let at = |i: usize| top * (1.0 - 1e-6 - i as f64 / 500.0);
    let i = (1..499).find(|i| off(at(*i)) * off(at(0)) < 0.0).unwrap();
    let (mut lo, mut hi) = (at(i), at(i - 1));
    for _ in 0..80 {
        let m = 0.5 * (lo + hi);
        if off(m) * off(hi) > 0.0 {
            hi = m;
        } else {
            lo = m;
        }
    }
    close(mode.propagation.unwrap().re, lo, 3e-3);
    assert_eq!(mode.cut_off, None);
}

/// A quarter of a coaxial line between mirrors, bent from a box.
fn quarter(inner: f64, outer: f64, length: f64) -> (WaveMesh, Vec<Port>, Vec<Wall>) {
    let r: Vec<f64> = steps(0.0, 1.0, 4)
        .into_iter()
        .map(|t| inner * (outer / inner).powf(t))
        .collect();
    let mut mesh = grid(&r, &steps(0.0, FRAC_PI_2, 6), &steps(0.0, length, 8), |_| 0);
    let ports = along(
        &mesh,
        length,
        PortKind::Guide {
            modes: 1,
            refer: Some(200.0),
        },
    );
    let walls = [inner, outer].map(|at| Wall {
        faces: faces(&mesh, |p| near(p[0], at)),
        kind: PERFECT,
    });
    bend(&mut mesh, |[r, a, z]| [r * a.cos(), r * a.sin(), z]);
    (mesh, ports, walls.to_vec())
}

#[test]
fn a_coaxial_line_between_mirrors() {
    let (inner, outer, length) = (1.0, 3.5, 20.0);
    let (mesh, ports, walls) = quarter(inner, outer, length);
    let mut model = model(&mesh, WallKind::Mirror);
    model.fills = vec![Fill::Wave(Medium::insulator(2.25, 0.0))];
    (model.ports, model.walls) = (ports, walls);
    let k = 0.06;
    let a = solved(&model, k);
    // A quarter carries a quarter of the current.
    let z = 4.0 * Z0 / (TAU * 1.5) * (outer / inner).ln();
    for m in a.modes.iter().flatten() {
        assert!(m.is_line && m.cut_off == Some(0.0));
        close(m.impedance().unwrap().re, z, 1e-2);
        close(m.propagation.unwrap().re, 1.5 * k, 1e-9);
    }
    let wanted = line(ONE * z, ONE * (1.5 * k * length), ONE * 200.0);
    assert!(a.scattering.s.off(&wanted) < 1e-2, "{:?}", a.scattering.s);
}

/// The far end closed by metal and a gap at the near one: `j Z tan(kL)`.
#[test]
fn a_gap_sees_a_closed_line() {
    let (inner, outer, length) = (1.0, 3.5, 20.0);
    let (mesh, mut ports, mut walls) = quarter(inner, outer, length);
    let end = ports.pop().unwrap();
    walls.push(Wall {
        faces: end.faces,
        kind: PERFECT,
    });
    ports[0].kind = PortKind::Gap { resistance: 50.0 };
    let mut model = model(&mesh, WallKind::Mirror);
    (model.ports, model.walls) = (ports, walls);
    for k in [0.02, 0.05, 0.11] {
        let a = solved(&model, k);
        let z = ONE / a.scattering.input_admittance(0);
        let wanted = 4.0 * Z0 / TAU * (outer / inner).ln() * (k * length).tan();
        assert!(z.re.abs() < 1e-6 * z.im.abs());
        close(z.im, wanted, 2e-2);
        close(a.scattering.s.at(0, 0).norm(), 1.0, 1e-9);
    }
    // Without a second conductor there is no gap.
    model.walls.remove(0);
    assert!(Waves::new(&model, WaveOptions::default()).is_err());
}

/// Walls of poor metal: `α = R/(2Z)` over both circumferences.
#[test]
fn a_line_of_poor_metal_loses() {
    let (inner, outer, length) = (1.0, 3.5, 20.0);
    let (mesh, ports, mut walls) = quarter(inner, outer, length);
    let metal = Metal::smooth(2e-2);
    walls
        .iter_mut()
        .for_each(|w| w.kind = WallKind::Metal(metal));
    let mut model = model(&mesh, WallKind::Mirror);
    (model.ports, model.walls) = (ports, walls);
    model.ports.iter_mut().for_each(|p| p.kind = guide(1));
    let k = 0.06;
    let a = solved(&model, k);
    let z = Z0 / TAU * (outer / inner).ln();
    let around = (1.0 / inner + 1.0 / outer) / TAU;
    let lost = metal.surface_resistance(k) * around / (2.0 * z) * length;
    let found = -a.scattering.s.at(1, 0).norm().ln();
    close(found, lost, 3e-2);
    let waves = Waves::new(&model, WaveOptions::default()).unwrap();
    let losses = waves.losses(&a.driven(0, 1.0), k);
    close(losses.walls, 1.0 - a.scattering.comes_out(0), 3e-2);
}

/// A sweep over a resonance between two windows says what single solutions
/// say, from few of them.
#[test]
fn a_sweep_is_as_good_as_its_points() {
    let length = 40.0;
    let mesh = grid(
        &steps(0.0, WIDE, 6),
        &steps(0.0, HIGH, 1),
        &steps(0.0, length, 10),
        |_| 0,
    );
    let mut model = model(&mesh, PERFECT);
    model.ports = along(&mesh, length, guide(1));
    // Two sheets of metal with a slot in the middle.
    let third = WIDE / 3.0;
    for z in [8.0, 32.0] {
        for (from, to) in [(0.0, third), (2.0 * third, WIDE)] {
            let on = |p: [f64; 3]| near(p[2], z) && p[0] > from - 1e-6 && p[0] < to + 1e-6;
            model.walls.push(Wall {
                faces: faces(&mesh, on),
                kind: PERFECT,
            });
        }
    }
    let numbers = steps(0.15, 0.25, 60);
    let mut waves = Waves::new(&model, WaveOptions::default()).unwrap();
    let mut heard = 0;
    let sweep = waves.sweep(&numbers, 1e-4, &mut |n| {
        heard = n;
        true
    });
    let sweep = sweep.unwrap();
    assert!(
        sweep.solved < 20 && sweep.solved == heard,
        "{}",
        sweep.solved
    );
    assert!(sweep.error < 1e-4);
    for i in [7, 22, 41, 55] {
        let alone = waves.at(numbers[i]).unwrap();
        assert!(alone.scattering.s.off(&sweep.points[i].scattering.s) < 1e-3);
    }
    // It does ring: somewhere much and somewhere little goes through. The peak
    // is narrower than the steps above.
    let fine = waves.sweep(&steps(0.15, 0.25, 1200), 1e-4, &mut |_| true);
    let fine = fine.unwrap();
    let through = fine.points.iter().map(|p| p.scattering.s.at(1, 0).norm());
    let (lo, hi) = through.fold((1.0f64, 0.0f64), |(l, h), v| (l.min(v), h.max(v)));
    assert!(lo < 0.4 && hi > 0.95, "{lo} {hi}");
    let stopped = waves.sweep(&numbers, 1e-4, &mut |n| n < 2);
    assert_eq!(stopped.unwrap_err(), kangal_waves::WaveError::Stopped);
}

#[test]
fn below_its_start_nothing_goes_through() {
    let mesh = grid(
        &steps(0.0, WIDE, 4),
        &steps(0.0, HIGH, 1),
        &steps(0.0, 20.0, 4),
        |_| 0,
    );
    let mut model = model(&mesh, PERFECT);
    model.ports = along(&mesh, 20.0, guide(1));
    let a = solved(&model, 0.1);
    assert_eq!(a.scattering.there, [false, false]);
}
