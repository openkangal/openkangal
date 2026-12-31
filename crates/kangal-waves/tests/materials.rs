// SPDX-License-Identifier: AGPL-3.0-or-later
//! Thin sheets, rough and coated metal, and materials that follow the
//! frequency or have directions, in a line and in a guide where the answer is
//! a formula. The numbers were worked out beside the program.

mod common;

use common::{close, faces, grid, model, near, steps};
use kangal_waves::{
    c64, water, wave_number, Coat, Conducts, Fill, Losses, Medium, Metal, Port, PortKind,
    Roughness, Scattering, Sheet, Wall, WallKind, WaveError, WaveMesh, WaveModel, WaveOptions,
    Waves, J, Z0,
};

const PERFECT: WallKind = WallKind::Metal(Metal::Perfect);
const COPPER: Conducts = Conducts {
    resistivity: 1.0 / 5.8e4,
    permeability: 1.0,
};
/// A wide guide of the X band.
const WIDE: f64 = 22.86;
const HIGH: f64 = 10.16;

fn at_both_ends(mesh: &WaveMesh, length: f64) -> Vec<Port> {
    [("In", 0.0), ("Out", length)]
        .map(|(name, z)| Port {
            name: name.into(),
            faces: faces(mesh, |p| near(p[2], z)),
            kind: PortKind::Guide {
                modes: 1,
                refer: None,
            },
        })
        .to_vec()
}

/// Two wide plates 2 mm apart, seen between mirrors: a plane wave.
fn plates(mesh: &WaveMesh) -> WaveModel<'_> {
    let mut out = model(mesh, WallKind::Mirror);
    out.walls = vec![Wall {
        faces: faces(mesh, |p| near(p[1], 0.0) || near(p[1], 2.0))
            .into_iter()
            .filter(|f| {
                let y = f.map(|v| mesh.nodes[v as usize][1]);
                near(y[0], y[1]) && near(y[1], y[2])
            })
            .collect(),
        kind: PERFECT,
    }];
    out
}

/// The answer with both planes at the faces of what stands between `from` and
/// `to`.
fn solved(model: &WaveModel, k: f64, [from, to, length]: [f64; 3]) -> (Scattering, Losses) {
    let mut waves = Waves::new(model, WaveOptions::default()).unwrap();
    let a = waves.at(k).unwrap();
    let ways = [from, length - to];
    let turn = |(m, l): (&Option<kangal_waves::PortMode>, f64)| {
        (J * m.as_ref().unwrap().propagation.unwrap() * l).exp()
    };
    let turns: Vec<c64> = a.modes.iter().zip(ways).map(turn).collect();
    let losses = waves.losses(&a.driven(0, 1.0), k);
    (a.scattering.moved(&turns).unwrap(), losses)
}

#[track_caller]
fn same(value: c64, re: f64, im: f64, off: f64) {
    let wanted = c64::new(re, im);
    // The two ports may have their signs the other way round.
    let least = (value - wanted).norm().min((value + wanted).norm());
    assert!(least < off, "{value} is not {wanted}");
}

#[test]
fn water_across_a_line() {
    let length = 15.0;
    let mesh = grid(&[0.0, 2.0], &[0.0, 2.0], &steps(0.0, length, 15), |p| {
        u32::from(p[2] > 5.0 && p[2] < 10.0)
    });
    let mut model = plates(&mesh);
    let (permittivity, law) = water(25.0).unwrap();
    model.fills.push(Fill::Wave(Medium {
        spread: Some(law),
        ..Medium::insulator(permittivity, 0.0)
    }));
    model.ports = at_both_ends(&mesh, length);
    let k = wave_number(3e9);
    let (s, losses) = solved(&model, k, [5.0, 10.0, length]);
    assert!((s.s.at(0, 0) - c64::new(-0.700793, 0.260845)).norm() < 1e-2);
    same(s.s.at(1, 0), -0.272353, -0.301622, 1e-2);
    close(losses.regions[1], 1.0 - s.comes_out(0), 1e-2);
    // The sweep follows the material too.
    let numbers: Vec<f64> = (0..21)
        .map(|i| wave_number(1e9 + 0.2e9 * f64::from(i)))
        .collect();
    let mut waves = Waves::new(&model, WaveOptions::default()).unwrap();
    let sweep = waves.sweep(&numbers, 1e-4, &mut |_| true).unwrap();
    assert!(sweep.solved < numbers.len());
    let single = waves.at(numbers[7]).unwrap();
    assert!(sweep.points[7].scattering.s.off(&single.scattering.s) < 1e-3);
}

#[test]
fn a_foil_across_a_line() {
    let length = 6.0;
    let mesh = grid(&[0.0, 2.0], &[0.0, 2.0], &steps(0.0, length, 4), |_| 0);
    let mut model = plates(&mesh);
    model.walls.push(Wall {
        faces: faces(&mesh, |p| near(p[2], 3.0)),
        kind: WallKind::Sheet(Sheet::Foil {
            metal: COPPER,
            thickness: 1e-4,
        }),
    });
    model.ports = at_both_ends(&mesh, length);
    let (s, losses) = solved(&model, wave_number(1e9), [3.0, 3.0, length]);
    let through = 20.0 * s.s.at(1, 0).norm().log10();
    assert!((through + 60.7765).abs() < 0.02, "{through}");
    close(losses.walls, 1.82729e-3, 5e-3);
}

/// A line that ends in metal sends back `(Zs - Z) / (Zs + Z)`.
#[test]
fn rough_and_coated_metal_at_the_end_of_a_line() {
    let length = 6.0;
    let mesh = grid(&[0.0, 2.0], &[0.0, 2.0], &steps(0.0, length, 4), |_| 0);
    let poor = Conducts {
        resistivity: 10.0,
        permeability: 1.0,
    };
    let k = wave_number(5e9);
    let depth = poor.skin_depth(k);
    for metal in [
        Metal::Lossy {
            of: poor,
            roughness: Roughness::Height(depth),
            coat: None,
        },
        Metal::Lossy {
            of: poor,
            roughness: Roughness::Times(1.0),
            coat: Some(Coat {
                of: COPPER,
                thickness: 2e-4,
            }),
        },
    ] {
        let mut model = plates(&mesh);
        model.walls.push(Wall {
            faces: faces(&mesh, |p| near(p[2], length)),
            kind: WallKind::Metal(metal),
        });
        model.ports = at_both_ends(&mesh, length);
        model.ports.pop();
        let mut waves = Waves::new(&model, WaveOptions::default()).unwrap();
        let a = waves.at(k).unwrap();
        let zs = metal.surface_impedance(k);
        let turn = (-J * (2.0 * k * length)).exp();
        let wanted = (zs - Z0) / (zs + Z0) * turn;
        let found = a.scattering.s.at(0, 0);
        assert!((found - wanted).norm() < 3e-3, "{found} is not {wanted}");
    }
}

#[test]
fn a_sheet_that_resists_across_a_guide() {
    let length = 20.0;
    let across = [steps(0.0, WIDE, 6), steps(0.0, HIGH, 2)];
    let mesh = grid(&across[0], &across[1], &steps(0.0, length, 10), |_| 0);
    let mut model = model(&mesh, PERFECT);
    let on = faces(&mesh, |p| near(p[2], 10.0));
    model.walls.push(Wall {
        faces: on.clone(),
        kind: WallKind::Sheet(Sheet::Resisting(500.0)),
    });
    model.ports = at_both_ends(&mesh, length);
    let k = wave_number(10e9);
    let (s, losses) = solved(&model, k, [10.0, 10.0, length]);
    assert!((s.s.at(0, 0) - c64::new(-0.332877, 0.0)).norm() < 1e-2);
    same(s.s.at(1, 0), 0.667123, 0.0, 1e-2);
    close(losses.walls, 0.444140, 1e-2);
    // The same as a resistor from below to above: its length over its width
    // makes it a sheet of 500 ohm again.
    model.walls[0].kind = WallKind::Sheet(Sheet::Parts {
        resistance: Some(500.0 * HIGH / WIDE),
        inductance: None,
        capacitance: None,
        in_a_row: true,
        length: HIGH / WIDE,
    });
    let (again, _) = solved(&model, k, [10.0, 10.0, length]);
    assert!(again.s.off(&s.s) < 1e-9);
    // On the outside there is nothing behind it.
    model.walls[0].faces = faces(&mesh, |p| near(p[1], 0.0));
    let refused = Waves::new(&model, WaveOptions::default());
    assert!(matches!(refused.err(), Some(WaveError::BadValue(_))));
}

/// Only what the material has along the field counts.
#[test]
fn a_slab_with_directions() {
    let length = 25.0;
    let mesh = grid(
        &steps(0.0, WIDE, 6),
        &steps(0.0, HIGH, 2),
        &steps(0.0, length, 15),
        |p| u32::from(p[2] > 10.0 && p[2] < 15.0),
    );
    let mut model = model(&mesh, PERFECT);
    model.fills.push(Fill::Wave(Medium {
        along: [2.5, 1.0, 0.6],
        ..Medium::insulator(4.0, 0.0)
    }));
    model.ports = at_both_ends(&mesh, length);
    let (s, _) = solved(&model, wave_number(10e9), [10.0, 15.0, length]);
    assert!((s.s.at(0, 0) - c64::new(-0.665204, 0.198812)).norm() < 1e-2);
    same(s.s.at(1, 0), -0.206093, -0.689567, 1e-2);
}

#[test]
fn what_does_not_fit_is_refused() {
    let mesh = grid(&steps(0.0, WIDE, 2), &[0.0, HIGH], &[0.0, 5.0, 10.0], |_| 0);
    let mut model = model(&mesh, PERFECT);
    model.fills = vec![Fill::Wave(Medium {
        along: [1.0, 2.0, 1.0],
        ..Medium::EMPTY
    })];
    model.ports = at_both_ends(&mesh, 10.0);
    let refused = |m: &WaveModel| Waves::new(m, WaveOptions::default()).err();
    assert!(matches!(refused(&model), Some(WaveError::Port(..))));
    model.fills = vec![Fill::Wave(Medium::EMPTY)];
    // A sheet along the guide reaches both ports.
    model.walls.push(Wall {
        faces: faces(&mesh, |p| near(p[0], 0.5 * WIDE)),
        kind: WallKind::Sheet(Sheet::Resisting(100.0)),
    });
    assert!(matches!(refused(&model), Some(WaveError::Port(..))));
    // The frequencies of a resonator are what is looked for.
    model.ports.clear();
    model.walls.clear();
    let (permittivity, law) = water(20.0).unwrap();
    model.fills = vec![Fill::Wave(Medium {
        spread: Some(law),
        ..Medium::insulator(permittivity, 0.0)
    })];
    assert!(Waves::closed(&model, WaveOptions::default()).is_err());
}
