// SPDX-License-Identifier: AGPL-3.0-or-later
//! Magnetostatics where the field is known exactly: layers of current,
//! magnet and iron between flat sides.
//!
//! The current of the layer runs along Y, the field along Z.

mod common;

use common::{close, column, grid, steps, walls, HALF, WHOLE};
use kangal_electro::magnetic::{
    is_beyond_knee, shielding, solve, solve_from, weakened, BhCurve, Given, Law, MagnetCurve,
    MagneticMaterial, MagneticModel, MagneticState, Remanence, Stack, Winding,
};
use kangal_electro::{ElectroError, ElectroMesh, Order, Outside, SolveOptions, WallEdge, MU_0};

const EMPTY: MagneticMaterial = MagneticMaterial::EMPTY;

/// 4 x 2 x 1 mm: room, 1 from x = 1 to 2, 2 beyond.
fn layers() -> ElectroMesh {
    let xs = [0.0, 0.5, 1.0, 1.5, 2.0, 3.0, 4.0];
    grid(&xs, &steps(0.0, 2.0, 2), &steps(0.0, 1.0, 2), |c| {
        u32::from(c[0] > 1.0) + u32::from(c[0] > 2.0)
    })
}

/// No field on the side x = 0; none leaves through x = 4.
fn sides() -> Outside {
    use WallEdge::{Across, Along};
    walls([Across, Along, Along, Along, Across, Across])
}

/// 1 A in all turns on 1 mm² of the layer.
fn winding(mesh: &ElectroMesh, current: f64, turns: f64) -> Winding {
    let own = (0..mesh.tets.len()).filter(|t| mesh.region[*t] == 1);
    Winding {
        name: "layer".into(),
        current,
        turns,
        density: own.map(|t| (t as u32, [0.0, 1.0, 0.0])).collect(),
    }
}

fn with(mesh: &ElectroMesh, beyond: MagneticMaterial, current: f64) -> MagneticState {
    let model = MagneticModel {
        mesh,
        materials: vec![EMPTY, EMPTY, beyond],
        windings: vec![winding(mesh, current, 5.0)],
        outside: sides(),
    };
    solve(&model, &SolveOptions::default()).unwrap()
}

#[test]
fn a_layer_of_current_has_the_field_of_ampere() {
    let mesh = layers();
    let s = with(&mesh, EMPTY, 2.0);
    let h = 10.0;
    for (t, b) in s.flux.iter().enumerate() {
        let depth = (mesh.centre(t)[0] - 1.0).clamp(0.0, 1.0);
        assert!(
            (b[2] + MU_0 * h * depth).abs() < 1e-8 * MU_0 * h,
            "{t} {b:?}"
        );
        assert!(b[0].abs() + b[1].abs() < 1e-8 * MU_0 * h);
    }
    // 2 mm deep in Y, 1 mm high: L = N² μ0 2 (1/3 + 2).
    let inductance = 25.0 * MU_0 * 2.0 * (1.0 / 3.0 + 2.0);
    close(s.inductance[0][0], inductance, 1e-8);
    close(s.linkages[0], 2.0 * inductance, 1e-8);
    close(s.energies.iter().sum(), 0.5 * 4.0 * inductance, 1e-8);
    // The field beyond presses on the layer with μ0 H² / 2 on 2 mm².
    close(s.forces[1].force[0], -1000.0 * MU_0 * h * h, 1e-7);
    assert!(s.closed.is_empty() && s.steps == 1 && s.remainder < 1e-8);
}

#[test]
fn first_order_is_near() {
    let mesh = layers();
    let model = MagneticModel {
        mesh: &mesh,
        materials: vec![EMPTY, EMPTY, EMPTY],
        windings: vec![winding(&mesh, 2.0, 5.0)],
        outside: sides(),
    };
    let options = SolveOptions {
        order: Order::First,
        ..SolveOptions::default()
    };
    let s = solve(&model, &options).unwrap();
    let inductance = 25.0 * MU_0 * 2.0 * (1.0 / 3.0 + 2.0);
    close(s.inductance[0][0], inductance, 0.05);
}

#[test]
fn a_magnet_between_sides_without_flux_works_against_itself() {
    let mesh = layers();
    let kept = 1.2e-6;
    let magnet = MagneticMaterial {
        law: Law::Straight(1.05),
        remanence: Remanence::Along([0.0, 0.0, kept]),
    };
    let mut outside = sides();
    outside.walls[0] = WallEdge::Along;
    let model = MagneticModel {
        mesh: &mesh,
        materials: vec![EMPTY, magnet, EMPTY],
        windings: Vec::new(),
        outside,
    };
    let h = -kept / (MU_0 * (3.0 + 1.05));
    for order in [Order::First, Order::Second] {
        let options = SolveOptions {
            order,
            ..SolveOptions::default()
        };
        let s = solve(&model, &options).unwrap();
        for (t, (b, field)) in s.flux.iter().zip(&s.field).enumerate() {
            close(field[2], h, 1e-8);
            let own = match mesh.region[t] {
                1 => kept + 1.05 * MU_0 * h,
                _ => MU_0 * h,
            };
            close(b[2], own, 1e-8);
        }
    }
}

/// The room of `layers`, whose sides the field runs along.
fn upright() -> Outside {
    let mut outside = sides();
    outside.walls[0] = WallEdge::Along;
    outside
}

/// All the flux from outside has to go through the room, beside each other
/// through 3 mm of air and 1 mm of a body.
#[test]
fn a_field_from_outside_gathers_in_iron() {
    let mesh = layers();
    let even = [0.0, 0.0, 0.05e-6];
    let mut model = MagneticModel {
        mesh: &mesh,
        materials: vec![EMPTY, MagneticMaterial::straight(200.0), EMPTY],
        windings: Vec::new(),
        outside: upright(),
    };
    let given = Given {
        even,
        ..Given::default()
    };
    let s = solve_from(&model, &given, &SolveOptions::default()).unwrap();
    let h = 4.0 * even[2] / (MU_0 * (3.0 + 200.0));
    for (t, b) in s.flux.iter().enumerate() {
        let own = if mesh.region[t] == 1 { 200.0 } else { 1.0 };
        close(b[2], own * MU_0 * h, 1e-7);
        close(s.field[t][2], h, 1e-7);
    }
    // Without a body it is there as it was given.
    model.materials[1] = EMPTY;
    let s = solve_from(&model, &given, &SolveOptions::default()).unwrap();
    assert!(s.flux.iter().all(|b| (b[2] / even[2] - 1.0).abs() < 1e-12));
    // It cannot stand on a side it is said to run along.
    let given = Given {
        even: [0.05e-6, 0.0, 0.0],
        ..Given::default()
    };
    let bad = solve_from(&model, &given, &SolveOptions::default());
    assert!(matches!(bad, Err(ElectroError::NoWay(_))));
}

/// 1 mm of magnet beside 3 mm of air, all flux inside the room: the magnet
/// works at `B = -3 μ0 H` and four times the field from outside.
#[test]
fn a_weakened_magnet_stays_weak() {
    let mesh = layers();
    let kept = 1.1125e-6;
    let curve = MagnetCurve::new(kept, 450.0, 1.05, 25.0 / 450.0).unwrap();
    let model = MagneticModel {
        mesh: &mesh,
        materials: vec![
            EMPTY,
            MagneticMaterial {
                law: Law::Magnet(curve),
                remanence: Remanence::Along([0.0, 0.0, kept]),
            },
            EMPTY,
        ],
        windings: Vec::new(),
        outside: upright(),
    };
    let one = |back: f64, shares: &[f64]| {
        let given = Given {
            even: [0.0, 0.0, back],
            shares,
        };
        solve_from(&model, &given, &SolveOptions::default()).unwrap()
    };
    let magnet = (0..mesh.tets.len()).find(|t| mesh.region[*t] == 1).unwrap();
    // Against it, so strong that it goes over its knee.
    let back = -0.35e-6;
    let hard = one(back, &[]);
    let (b, h) = (hard.flux[magnet][2], hard.field[magnet][2]);
    close(b + 3.0 * MU_0 * h, 4.0 * back, 1e-7);
    let lost = kept - 0.05 * MU_0 * 450.0;
    let on_curve = kept + 1.05 * MU_0 * h - lost * (-(h + 450.0) / 25.0).exp();
    assert!(h > -450.0, "{h}");
    assert!((b - on_curve).abs() < 1e-6 * kept, "{b} {on_curve}");
    let shares = weakened(&model, &hard, &[]);
    let left = shares[magnet];
    close(left, 1.0 - lost * (-(h + 450.0) / 25.0).exp() / kept, 1e-6);
    assert!(left < 0.9 && is_beyond_knee(left));
    assert!((0..mesh.tets.len()).all(|t| mesh.region[t] == 1 || shares[t] == 1.0));
    // Alone again it runs on the line back.
    let after = one(0.0, &shares);
    close(
        after.field[magnet][2],
        -left * kept / (MU_0 * (3.0 + 1.05)),
        1e-6,
    );
    let same = weakened(&model, &after, &shares);
    close(same[magnet], left, 1e-9);
}

/// A tube across the field, twice as wide as its bore: the field in it is
/// `4 m / ((m + 1)² - (m - 1)² / 4)` of that outside.
#[test]
fn a_tube_keeps_a_field_away() {
    let ring = |c: [f64; 3]| (2.0..4.0).contains(&c[0].abs().max(c[1].abs()));
    let (mesh, outside) = column([&WHOLE, &WHOLE], [WallEdge::Along; 2], ring);
    let m: f64 = 10.0;
    let model = MagneticModel {
        mesh: &mesh,
        materials: vec![EMPTY, MagneticMaterial::straight(m)],
        windings: Vec::new(),
        outside,
    };
    let even = [1e-6, 0.0, 0.0];
    let given = Given {
        even,
        ..Given::default()
    };
    let s = solve_from(&model, &given, &SolveOptions::default()).unwrap();
    let inside = 4.0 * m / ((m + 1.0).powi(2) - 0.25 * (m - 1.0).powi(2));
    let [mean, worst] = shielding(&model, &s, even).unwrap();
    // The circles of this mesh have 16 corners and less.
    close(mean, 1.0 / inside, 0.05);
    assert!(worst <= mean && worst > 0.8 * mean, "{worst} {mean}");
    // Nothing is closed in by the bore's own filling.
    let full = MagneticModel {
        materials: vec![EMPTY, EMPTY],
        ..model.clone()
    };
    let s = solve_from(&full, &given, &SolveOptions::default()).unwrap();
    close(shielding(&full, &s, even).unwrap()[0], 1.0, 1e-9);
}

/// The layer of current drives as many A/mm through iron taken as a stack.
#[test]
fn a_stack_answers_along_and_through_its_sheets() {
    let mesh = layers();
    for (through, permeability) in [([1.0, 0.0, 0.0], 4750.05), ([0.0, 0.0, 1.0], 19.924_288)] {
        let stack = Stack::new(Law::Straight(5000.0), through, 0.95).unwrap();
        let own = MagneticMaterial {
            law: Law::Stack(stack),
            remanence: Remanence::None,
        };
        let s = with(&mesh, own, 0.2);
        let end = s.flux.iter().zip(&mesh.region).find(|(_, r)| **r == 2);
        close(end.unwrap().0[2], -permeability * MU_0, 1e-6);
        assert_eq!(s.steps, 1);
    }
}

#[test]
fn iron_follows_its_curve() {
    let mesh = layers();
    let curve =
        BhCurve::new(&[[0.2, 1.0e-6], [0.3, 1.2e-6], [1.0, 1.5e-6], [6.0, 1.7e-6]]).unwrap();
    let iron = MagneticMaterial {
        law: Law::Curve(curve),
        remanence: Remanence::None,
    };
    // 5 turns: H is five times the current.
    let s = with(&mesh, iron.clone(), 0.2);
    for (t, b) in s.flux.iter().enumerate() {
        if mesh.region[t] == 2 {
            close(b[2], -1.5e-6, 1e-5);
        }
    }
    assert!(s.beyond.is_empty() && s.steps > 1);
    // The inductance is the slope of the linkage. 1 A/mm is a point of the
    // curve, where its slope goes on but not how it bends: beyond it, at 25
    // times the slope before, it falls by 5 % within 0.005 A/mm. So the step
    // is small.
    let d = 1e-5;
    let near = [-d, d].map(|d| with(&mesh, iron.clone(), 0.2 + d).linkages[0]);
    close(s.inductance[0][0], (near[1] - near[0]) / (2.0 * d), 2e-3);
    // Full iron is said, and adds only what empty space does.
    let s = with(&mesh, iron, 2.0);
    assert_eq!(s.beyond, [2]);
    let end = s.flux.iter().zip(&mesh.region).find(|(_, r)| **r == 2);
    close(end.unwrap().0[2], -(1.7e-6 + MU_0 * 4.0), 1e-5);
}

#[test]
fn values_that_cannot_be_are_refused() {
    let mesh = layers();
    let model = MagneticModel {
        mesh: &mesh,
        materials: vec![EMPTY, EMPTY, MagneticMaterial::straight(0.0)],
        windings: Vec::new(),
        outside: sides(),
    };
    let bad = solve(&model, &SolveOptions::default());
    assert!(matches!(bad, Err(ElectroError::BadValue(_))));
}

/// `way` A/mm² upwards in the wire, as far as it is in the room.
fn upwards(mesh: &ElectroMesh, outside: Outside, way: impl Fn(f64) -> f64) -> MagneticState {
    let own = (0..mesh.tets.len()).filter(|t| mesh.region[*t] == 1);
    let wire = Winding {
        name: "wire".into(),
        current: 1.0,
        turns: 1.0,
        density: own
            .map(|t| (t as u32, [0.0, 0.0, way(mesh.centre(t)[0])]))
            .collect(),
    };
    let model = MagneticModel {
        mesh,
        materials: vec![EMPTY; 2],
        windings: vec![wire],
        outside,
    };
    solve(&model, &SolveOptions::default()).unwrap()
}

/// A wire in the middle, cut by one flat side and by two: the field is
/// `μ0 I / 2πr` with the current of the whole wire.
#[test]
fn a_part_of_a_wire_has_the_field_of_the_whole() {
    let across = [WallEdge::Across; 2];
    let shares: [([&[f64]; 2], f64); 3] = [
        ([&WHOLE, &WHOLE], 1.0),
        ([&HALF, &WHOLE], 0.5),
        ([&HALF, &HALF], 0.25),
    ];
    for (coordinates, share) in shares {
        let middle = |c: [f64; 3]| c[0].abs() < 1.0 && c[1].abs() < 1.0;
        let (mesh, outside) = column(coordinates, across, middle);
        let s = upwards(&mesh, outside, |_| 1.0);
        let in_room: f64 = (0..mesh.tets.len())
            .filter(|t| mesh.region[*t] == 1)
            .map(|t| mesh.volume(t))
            .sum();
        let current = in_room / share;
        let (mut found, mut wanted) = (0.0, 0.0);
        for (t, b) in s.flux.iter().enumerate() {
            let [x, y, _] = mesh.centre(t);
            let r = x.hypot(y);
            if r > 2.0 {
                found += mesh.volume(t) * (x * b[1] - y * b[0]) / r;
                wanted += mesh.volume(t) * MU_0 * current / (std::f64::consts::TAU * r);
            }
        }
        close(found, wanted, 0.02);
    }
}

/// Beside a flat side the field runs along, a wire is one of a pair with
/// opposite currents: half of its energy is there.
#[test]
fn a_wire_beside_a_flat_side_is_half_of_a_pair() {
    let along = [WallEdge::Along; 2];
    let wire = |c: [f64; 3]| (2.0..3.0).contains(&c[0].abs()) && c[1].abs() < 1.0;
    let [half, pair] = [HALF.as_slice(), &WHOLE].map(|xs| {
        let (mesh, outside) = column([xs, &WHOLE], along, wire);
        upwards(&mesh, outside, f64::signum).inductance[0][0]
    });
    close(half, 0.5 * pair, 0.01);
}
