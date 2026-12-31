// SPDX-License-Identifier: AGPL-3.0-or-later
//! Insulators that leak, between flat plates: the two layers of Maxwell and
//! K. W. Wagner, whose field and losses are known exactly.

mod common;

use common::{close, grid, side, steps, walls};
use kangal_electro::electric::{
    solve_leaking, Conductor, ConductorOn, Drive, ElectricModel, LeakingModel, LeakingState,
    Permittivity, Swings,
};
use kangal_electro::{ElectroError, ElectroMesh, Order, SolveOptions, WallEdge, EPSILON_0};
use kangal_linsolve::c64;
use std::f64::consts::TAU;
use Permittivity::Same;

/// mm² of the layers, and how thick they are.
const AREA: f64 = 30.0;
const THICK: [f64; 2] = [1.0, 3.0];
const BETTER: [f64; 2] = [4.0, 2.0];
/// S/mm: they differ by five powers of ten.
const LEAK: [f64; 2] = [1e-13, 1e-18];

fn plate(name: &str, faces: Vec<[u32; 3]>, volts: f64) -> Conductor {
    Conductor {
        name: name.into(),
        on: ConductorOn {
            regions: Vec::new(),
            faces,
        },
        drive: Drive::Voltage(volts),
    }
}

/// The two layers; the upper one in two halves, of regions 1 and 2.
fn layers() -> ElectroMesh {
    let zs = [0.0, 0.5, 1.0, 1.75, 2.5, 4.0];
    grid(&steps(0.0, 5.0, 3), &steps(0.0, 6.0, 3), &zs, |c| {
        u32::from(c[2] > 1.0) + u32::from(c[2] > 2.5)
    })
}

fn field<'a>(mesh: &'a ElectroMesh, permittivity: [f64; 3]) -> ElectricModel<'a> {
    ElectricModel {
        mesh,
        permittivity: permittivity.map(Same).to_vec(),
        conductors: vec![
            plate("low", side(mesh, 4), 0.0),
            plate("high", side(mesh, 5), 100.0),
        ],
        charges: Vec::new(),
        outside: walls([WallEdge::Along; 6]),
    }
}

fn model(mesh: &ElectroMesh, swings: Option<Swings>) -> LeakingModel<'_> {
    let [a, b] = BETTER;
    let [k, m] = LEAK;
    LeakingModel {
        field: field(mesh, [a, b, b]),
        conductivity: [k, m, m].map(Same).to_vec(),
        loss: vec![0.0; 3],
        swings,
    }
}

fn swinging(frequency: f64) -> Option<Swings> {
    let given = [0.0, 100.0].map(|v| Some(c64::new(v, 0.0)));
    Some(Swings {
        frequency,
        voltages: given.to_vec(),
    })
}

fn run(model: &LeakingModel) -> LeakingState {
    solve_leaking(model, &SolveOptions::default()).unwrap()
}

fn near(a: c64, b: c64, part: f64) {
    let off = (a - b).norm_sqr().sqrt();
    assert!(off <= part * b.norm_sqr().sqrt(), "{a} instead of {b}");
}

#[test]
fn a_settled_voltage_parts_as_the_layers_leak() {
    let mesh = layers();
    // J = V / Σ d/σ: nearly all of the voltage is across the better one.
    let current = 100.0 / (THICK[0] / LEAK[0] + THICK[1] / LEAK[1]);
    for order in [Order::First, Order::Second] {
        let options = SolveOptions {
            order,
            ..SolveOptions::default()
        };
        let s = solve_leaking(&model(&mesh, None), &options).unwrap();
        close(s.currents[1].re, current * AREA, 1e-6);
        close(s.currents[0].re, -current * AREA, 1e-6);
        close(s.admittance[1][1].re, current * AREA / 100.0, 1e-6);
        for (t, e) in s.field[0].iter().enumerate() {
            let own = LEAK[usize::from(mesh.region[t] > 0)];
            close(e[2], -current / own, 1e-6);
        }
        // The charge of the upper plate is that of its layer's field.
        let charge = EPSILON_0 * BETTER[1] * current / LEAK[1] * AREA;
        close(s.charges[1].re, charge, 1e-6);
        assert!(s.balance < 1e-6, "{}", s.balance);
        assert!(s.level.is_empty());
    }
}

/// Slow, the layers part the voltage as they leak, fast, as they are
/// polarised, and in between they lose what one of them alone would not.
#[test]
fn two_layers_lose_as_maxwell_and_wagner_say() {
    let mesh = layers();
    let settled = run(&model(&mesh, None));
    for frequency in [1e-6, 0.1, 50.0] {
        let s = run(&model(&mesh, swinging(frequency)));
        let turning = TAU * frequency;
        let one = |i: usize| c64::new(LEAK[i], turning * EPSILON_0 * BETTER[i]);
        let of = |i: usize| c64::new(THICK[i], 0.0) / one(i);
        let wanted = c64::new(AREA, 0.0) / (of(0) + of(1));
        near(s.admittance[1][1], wanted, 1e-7);
        near(s.currents[1], wanted * 100.0, 1e-7);
        let heat = mesh.tets.iter().enumerate();
        let heat: f64 = heat.map(|(t, _)| mesh.volume(t) * s.heat[t]).sum();
        close(heat, 1e4 * wanted.re, 1e-6);
        assert!(s.balance < 1e-6, "{}", s.balance);
    }
    let slow = run(&model(&mesh, swinging(1e-9)));
    for (a, b) in slow.field[0].iter().zip(&settled.field[0]) {
        close(a[2], b[2], 1e-3);
    }
}

#[test]
fn a_loss_angle_makes_heat() {
    let mesh = layers();
    let mut m = model(&mesh, swinging(1000.0));
    m.field = field(&mesh, [2.0; 3]);
    m.conductivity = vec![Same(0.0); 3];
    m.loss = vec![0.01; 3];
    let s = run(&m);
    let capacity = EPSILON_0 * 2.0 * AREA / 4.0;
    let put_in = s.currents[1].re * 100.0;
    close(put_in, TAU * 1000.0 * capacity * 0.01 * 1e4, 1e-8);
    close(s.currents[1].im, TAU * 1000.0 * capacity * 100.0, 1e-8);
    // The mean of the energy that swings.
    close(s.energy, 0.5 * capacity * 1e4, 1e-8);
}

#[test]
fn what_leaks_but_reaches_no_electrode_comes_to_one_voltage() {
    let mesh = layers();
    let mut m = model(&mesh, None);
    // The middle one leaks between two that do not.
    m.field = field(&mesh, [4.0, 2.0, 2.0]);
    m.conductivity = [0.0, 1e-15, 0.0].map(Same).to_vec();
    let bad = solve_leaking(&m, &SolveOptions::default());
    // As metal it is out of the field, and nothing else leaks.
    assert!(matches!(bad, Err(ElectroError::BadValue(_))));
    m.conductivity[0] = Same(1e-17);
    m.conductivity[1] = Same(0.0);
    m.conductivity[2] = Same(1e-12);
    // Both ends are at the voltage of their plates.
    let s = run(&m);
    for (t, e) in s.field[0].iter().enumerate() {
        match mesh.region[t] {
            1 => close(e[2], -100.0 / 1.5, 1e-4),
            _ => assert!(e[2].abs() < 1e-3, "{e:?}"),
        }
    }
}

/// A laminate conducts and polarises along its sheets better than across.
#[test]
fn values_by_direction_count_along_their_axis() {
    let mesh = layers();
    let by =
        |v: [f64; 3]| Permittivity::Tensor([[v[0], 0.0, 0.0], [0.0, v[1], 0.0], [0.0, 0.0, v[2]]]);
    let mut m = model(&mesh, swinging(50.0));
    m.field.permittivity = vec![by([5.0, 5.0, 3.0]); 3];
    m.conductivity = vec![by([1e-14, 1e-14, 1e-16]); 3];
    let s = run(&m);
    let across = c64::new(1e-16, TAU * 50.0 * EPSILON_0 * 3.0);
    near(s.admittance[1][1], across * (AREA / 4.0), 1e-8);
}

#[test]
fn what_cannot_be_is_refused() {
    let mesh = layers();
    let refused = |m: LeakingModel| {
        let found = solve_leaking(&m, &SolveOptions::default());
        assert!(matches!(found, Err(ElectroError::BadValue(_))));
    };
    refused(model(&mesh, swinging(0.0)));
    refused(LeakingModel {
        loss: vec![-0.1; 3],
        ..model(&mesh, None)
    });
    let mut charged = model(&mesh, None);
    charged.field.conductors[1].drive = Drive::Charge(1e-9);
    refused(charged);
}
