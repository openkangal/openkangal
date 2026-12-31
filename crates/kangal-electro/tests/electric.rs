// SPDX-License-Identifier: AGPL-3.0-or-later
//! Electrostatics between flat plates, where the field is known exactly.

mod common;

use common::{close, grid, side, steps, walls};
use kangal_electro::electric::{
    solve, Charge, ChargeOn, Conductor, ConductorOn, Drive, ElectricModel, Permittivity,
};
use kangal_electro::{ElectroError, ElectroMesh, Order, SolveOptions, WallEdge, EPSILON_0};

const SAME: Permittivity = Permittivity::Same(1.0);
const ALONG: [WallEdge; 6] = [WallEdge::Along; 6];

fn plate(name: &str, faces: Vec<[u32; 3]>, drive: Drive) -> Conductor {
    Conductor {
        name: name.into(),
        on: ConductorOn {
            regions: Vec::new(),
            faces,
        },
        drive,
    }
}

fn both() -> [SolveOptions<'static>; 2] {
    [Order::First, Order::Second].map(|order| SolveOptions {
        order,
        ..SolveOptions::default()
    })
}

/// Two layers, 1 mm of 4 and 3 mm of 2, on 5 x 6 mm.
fn layers() -> ElectroMesh {
    let zs = [0.0, 0.5, 1.0, 2.0, 3.0, 4.0];
    grid(&steps(0.0, 5.0, 3), &steps(0.0, 6.0, 3), &zs, |c| {
        u32::from(c[2] > 1.0)
    })
}

#[test]
fn layers_between_plates_are_capacitors_in_a_row() {
    let mesh = layers();
    let model = ElectricModel {
        mesh: &mesh,
        permittivity: vec![Permittivity::Same(4.0), Permittivity::Same(2.0)],
        conductors: vec![
            plate("low", side(&mesh, 4), Drive::Voltage(0.0)),
            plate("high", side(&mesh, 5), Drive::Voltage(100.0)),
        ],
        charges: Vec::new(),
        outside: walls(ALONG),
    };
    let c = EPSILON_0 * 30.0 / (1.0 / 4.0 + 3.0 / 2.0);
    for options in both() {
        let s = solve(&model, &options).unwrap();
        close(s.capacitance[1][1], c, 1e-9);
        close(s.capacitance[0][1], -c, 1e-9);
        close(s.between(0, 1), c, 1e-9);
        close(s.charges[1], 100.0 * c, 1e-9);
        close(s.energy, 0.5 * c * 1e4, 1e-9);
        close(s.energies.iter().sum(), s.energy, 1e-9);
        // The flux density is the same in both layers.
        let density = 100.0 * c / 30.0;
        for (t, e) in s.field.iter().enumerate() {
            let own = [4.0, 2.0][mesh.region[t] as usize];
            close(e[2], -density / EPSILON_0 / own, 1e-8);
            assert!(e[0].abs() + e[1].abs() < 1e-8);
        }
        assert!(s.remainder < 1e-9);
    }
}

#[test]
fn a_plate_that_hangs_free_takes_the_voltage_between() {
    // A metal sheet from 1 to 2 mm between plates 5 mm apart.
    let zs = [0.0, 0.5, 1.0, 2.0, 3.5, 5.0];
    let mesh = grid(&steps(0.0, 4.0, 2), &steps(0.0, 4.0, 2), &zs, |c| {
        u32::from(c[2] > 1.0 && c[2] < 2.0)
    });
    let sheet = |charge| Conductor {
        name: "sheet".into(),
        on: ConductorOn {
            regions: vec![1],
            faces: Vec::new(),
        },
        drive: Drive::Charge(charge),
    };
    let model = |charge| ElectricModel {
        mesh: &mesh,
        permittivity: vec![SAME, SAME],
        conductors: vec![
            plate("low", side(&mesh, 4), Drive::Voltage(0.0)),
            sheet(charge),
            plate("high", side(&mesh, 5), Drive::Voltage(80.0)),
        ],
        charges: Vec::new(),
        outside: walls(ALONG),
    };
    let s = solve(&model(0.0), &SolveOptions::default()).unwrap();
    close(s.voltages[1], 20.0, 1e-9);
    assert!(s.charges[1].abs() < 1e-9 * s.charges[2]);
    // Pulled the same way on both sides.
    let one = 0.5 * EPSILON_0 * 20.0 * 20.0 * 16.0 * 1000.0;
    assert!(s.forces[1].force[2].abs() < 1e-8 * one);

    // With a charge the two sides differ: F = q (E below + E above) / 2.
    let q = 40.0 * EPSILON_0 * 16.0;
    let s = solve(&model(q), &SolveOptions::default()).unwrap();
    close(s.charges[1], q, 1e-9);
    // V/1 + (V - 80)/3 = 40.
    close(s.voltages[1], 50.0, 1e-9);
    let (below, above) = (-50.0, -10.0);
    close(
        s.forces[1].force[2],
        1000.0 * q * 0.5 * (below + above),
        1e-8,
    );
    let about = s.forces[1].torque_about([2.0, 2.0, 0.0]);
    assert!(about
        .iter()
        .all(|t| t.abs() < 1e-7 * s.forces[1].force[2].abs()));
}

#[test]
fn mirrors_do_not_push_a_sheet_they_cut() {
    // An even field over a sheet that reaches all four mirrors, with elements
    // less high at the mirror at x = 0 than at the one at x = 4.
    let mut mesh = grid(
        &steps(0.0, 4.0, 2),
        &steps(0.0, 4.0, 2),
        &[0.0, 1.0, 2.5, 4.0],
        |c| u32::from(c[2] < 1.0),
    );
    for p in &mut mesh.nodes {
        if p[0] == 0.0 && p[2] == 2.5 {
            p[2] = 2.0;
        }
    }
    let sheet = Conductor {
        name: "sheet".into(),
        on: ConductorOn {
            regions: vec![1],
            faces: Vec::new(),
        },
        drive: Drive::Voltage(0.0),
    };
    let model = ElectricModel {
        mesh: &mesh,
        permittivity: vec![SAME, SAME],
        conductors: vec![sheet, plate("high", side(&mesh, 5), Drive::Voltage(60.0))],
        charges: Vec::new(),
        outside: walls(ALONG),
    };
    let pull = 1000.0 * 0.5 * EPSILON_0 * 20.0 * 20.0 * 16.0;
    for options in both() {
        let of = solve(&model, &options).unwrap().forces[1];
        close(of.force[2], pull, 1e-8);
        assert!(of.force[0].abs() + of.force[1].abs() < 1e-8 * pull);
        let about = of.torque_about([2.0, 2.0, 1.0]);
        assert!(about.iter().all(|t| t.abs() < 1e-7 * pull));
    }
}

#[test]
fn charge_inside_an_insulator_bends_the_potential() {
    // Between grounded walls: φ = ρ z (d - z) / 2ε.
    let mesh = grid(
        &steps(0.0, 2.0, 1),
        &steps(0.0, 2.0, 1),
        &steps(0.0, 4.0, 4),
        |_| 1,
    );
    let mut outside = ALONG;
    outside[4] = WallEdge::Across;
    outside[5] = WallEdge::Across;
    let density = 3e-12;
    let model = ElectricModel {
        mesh: &mesh,
        permittivity: vec![SAME, Permittivity::Same(2.5)],
        conductors: Vec::new(),
        charges: vec![Charge {
            name: "inside".into(),
            on: ChargeOn::Region { region: 1, density },
        }],
        outside: walls(outside),
    };
    let s = solve(&model, &SolveOptions::default()).unwrap();
    for (p, x) in s.potential.iter().zip(&mesh.nodes) {
        let wanted = density * x[2] * (4.0 - x[2]) / (2.0 * 2.5 * EPSILON_0);
        assert!(
            (p - wanted).abs() < 1e-8 * density / EPSILON_0,
            "{p} {wanted}"
        );
    }
    // The body is pulled to neither side.
    let force = s.forces[1].force;
    assert!(force.iter().all(|f| f.abs() < 1e-9));
}

#[test]
fn a_charged_sheet_makes_a_step_of_the_field() {
    let mesh = grid(
        &steps(0.0, 2.0, 1),
        &steps(0.0, 2.0, 1),
        &steps(0.0, 4.0, 4),
        |_| 0,
    );
    let mut faces = Vec::new();
    for t in &mesh.tets {
        for f in kangal_field::TET_FACES {
            let f = f.map(|k| t[k]);
            let at = |v: &u32| (mesh.nodes[*v as usize][2] - 1.0).abs() < 1e-9;
            if f.iter().all(at) {
                let mut key = f;
                key.sort_unstable();
                faces.push(key);
            }
        }
    }
    faces.sort_unstable();
    faces.dedup();
    let mut outside = ALONG;
    outside[4] = WallEdge::Across;
    outside[5] = WallEdge::Across;
    let density = 1e-11;
    let model = ElectricModel {
        mesh: &mesh,
        permittivity: vec![SAME],
        conductors: Vec::new(),
        charges: vec![Charge {
            name: "sheet".into(),
            on: ChargeOn::Faces { faces, density },
        }],
        outside: walls(outside),
    };
    for options in both() {
        let s = solve(&model, &options).unwrap();
        for (t, e) in s.field.iter().enumerate() {
            let wanted = if mesh.centre(t)[2] < 1.0 { -0.75 } else { 0.25 };
            close(e[2], wanted * density / EPSILON_0, 1e-8);
        }
    }
}

#[test]
fn what_has_no_answer_is_refused() {
    let mesh = layers();
    let model = |conductors| ElectricModel {
        mesh: &mesh,
        permittivity: vec![SAME, SAME],
        conductors,
        charges: Vec::new(),
        outside: walls(ALONG),
    };
    let solve = |m: &ElectricModel| solve(m, &SolveOptions::default()).err();
    let floating = plate("one", side(&mesh, 4), Drive::Charge(1e-9));
    assert_eq!(solve(&model(vec![floating])), Some(ElectroError::NoVoltage));
    let low = |name: &str, v| plate(name, side(&mesh, 4), Drive::Voltage(v));
    let touching = model(vec![low("a", 1.0), low("b", 2.0)]);
    assert!(matches!(
        solve(&touching),
        Some(ElectroError::Touching(_, _))
    ));
    let mut bad = model(vec![low("a", 1.0)]);
    bad.permittivity[1] = Permittivity::Same(0.0);
    assert!(matches!(solve(&bad), Some(ElectroError::BadValue(_))));
    bad.permittivity.pop();
    assert!(matches!(solve(&bad), Some(ElectroError::BadMesh(_))));
}
