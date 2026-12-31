// SPDX-License-Identifier: AGPL-3.0-or-later
//! The open space beyond a room with flat sides: the same sources in a room
//! four times as large say what the small one should give.

mod common;

use common::{grid, walls};
use kangal_electro::electric::{
    self, Charge, ChargeOn, Conductor, ConductorOn, Drive, ElectricModel, Permittivity,
};
use kangal_electro::magnetic::{self, MagneticMaterial, MagneticModel, Winding};
use kangal_electro::{ElectroMesh, Outside, SolveOptions, WallEdge, ROUND};
use kangal_field::vec3::{norm, V3};
use WallEdge::{Across, Along};

/// Of the small room.
const RADIUS: f64 = 4.0;

/// From the middle outwards; `far`: on to four times the radius with the same
/// steps inside.
fn half(far: bool) -> Vec<f64> {
    let mut out: Vec<f64> = (0..=4).map(f64::from).collect();
    if far {
        out.extend([5.0, 6.5, 8.5, 12.0, 16.0]);
    }
    out
}

fn whole(far: bool) -> Vec<f64> {
    let right = half(far);
    let left = right.iter().skip(1).rev().map(|x| -x);
    left.chain(right.iter().copied()).collect()
}

/// A room round along `free`, its squares and cubes bent to circles and
/// balls, with a flat side through the middle at the lower end of each axis
/// that has one in `flat`. Region 1 is what `source` says.
fn room(
    far: bool,
    free: [bool; 3],
    flat: [Option<WallEdge>; 3],
    source: impl Fn(V3) -> bool,
) -> (ElectroMesh, Outside) {
    regions(far, free, flat, |c| u32::from(source(c)))
}

/// The same with the region of every place.
fn regions(
    far: bool,
    free: [bool; 3],
    flat: [Option<WallEdge>; 3],
    region: impl Fn(V3) -> u32,
) -> (ElectroMesh, Outside) {
    let axis = |k: usize| match (free[k], flat[k]) {
        (false, _) => vec![0.0, 1.0],
        (true, None) => whole(far),
        (true, Some(_)) => half(far),
    };
    let mut mesh = grid(&axis(0), &axis(1), &axis(2), region);
    for f in &mut mesh.outer {
        let (k, high) = (usize::from(f.side) / 2, f.side % 2 == 1);
        if free[k] && (high || flat[k].is_none()) {
            f.side = ROUND;
        }
    }
    for p in &mut mesh.nodes {
        let own = [0, 1, 2].map(|k| if free[k] { p[k] } else { 0.0 });
        let most = own.iter().fold(0.0, |m: f64, v| m.max(v.abs()));
        if most > 0.0 {
            (0..3)
                .filter(|k| free[*k])
                .for_each(|k| p[k] *= most / norm(own));
        }
    }
    let of = |k: usize| flat[k].unwrap_or(Along);
    let outside = Outside {
        radius: if far { 4.0 * RADIUS } else { RADIUS },
        free,
        ..walls([of(0), of(0), of(1), of(1), of(2), of(2)])
    };
    (mesh, outside)
}

/// Off its value in the large room, as a part of it.
fn off(value: impl Fn(bool) -> f64) -> f64 {
    let (near, far) = (value(false), value(true));
    println!("{near:e} {far:e} {:.5}", near / far - 1.0);
    (near / far - 1.0).abs()
}

/// The energy of an even charge.
fn charged(
    free: [bool; 3],
    flat: [Option<WallEdge>; 3],
    source: impl Fn(V3) -> bool + Copy,
) -> f64 {
    off(|far| {
        let (mesh, outside) = room(far, free, flat, source);
        let on = ChargeOn::Region {
            region: 1,
            density: 1e-12,
        };
        let model = ElectricModel {
            mesh: &mesh,
            permittivity: vec![Permittivity::Same(1.0); 2],
            conductors: Vec::new(),
            charges: vec![Charge {
                name: "charge".into(),
                on,
            }],
            outside,
        };
        electric::solve(&model, &SolveOptions::default())
            .unwrap()
            .energy
    })
}

/// The inductance of a wire along the slice.
fn wired(flat: [Option<WallEdge>; 3], source: impl Fn(V3) -> bool + Copy) -> f64 {
    off(|far| {
        let (mesh, outside) = room(far, [true, true, false], flat, source);
        let own = (0..mesh.tets.len()).filter(|t| mesh.region[*t] == 1);
        let wire = Winding {
            name: "wire".into(),
            current: 1.0,
            turns: 1.0,
            density: own.map(|t| (t as u32, [0.0, 0.0, 1.0])).collect(),
        };
        let model = MagneticModel {
            mesh: &mesh,
            materials: vec![MagneticMaterial::EMPTY; 2],
            windings: vec![wire],
            outside,
        };
        magnetic::solve(&model, &SolveOptions::default())
            .unwrap()
            .inductance[0][0]
    })
}

/// A cube of side 1 off the middle.
fn corner(c: V3) -> bool {
    c.iter().all(|x| (1.0..2.0).contains(x))
}

/// A square of side 1 off the middle, along the slice.
fn beside(c: V3) -> bool {
    c[..2].iter().all(|x| (1.0..2.0).contains(x))
}

/// Four wires in a square, each the other way than its neighbours, and the
/// same with the sides mixed: two wires and their images. The outside of
/// two opposite wires would put the four off by 1.3 %.
#[test]
fn a_quarter_of_wires_goes_on_as_the_whole_does() {
    let (four, pair) = (
        wired([Some(Along), Some(Along), None], beside),
        wired([Some(Along), Some(Across), None], beside),
    );
    assert!(four < 2e-4 && pair < 2e-3, "{four} {pair}");
}

#[test]
fn charges_beside_flat_sides_go_on_as_the_whole_does() {
    let column = [true, true, false];
    let ball = [true; 3];
    for (free, flat) in [
        (column, [Some(Across), Some(Across), None]),
        (column, [Some(Across), Some(Along), None]),
        (column, [Some(Across), None, None]),
        (ball, [Some(Along), Some(Along), Some(Along)]),
        (ball, [Some(Along), Some(Along), None]),
        (ball, [Some(Across), Some(Along), None]),
        (ball, [Some(Across), Some(Across), None]),
        (ball, [Some(Across), Some(Across), Some(Across)]),
    ] {
        let source = if free[2] { corner } else { beside };
        // A net charge is told as well as its ball of flat triangles is round.
        let within = if free[2] && !flat.contains(&Some(Across)) {
            2e-3
        } else {
            2e-4
        };
        let off = charged(free, flat, source);
        assert!(off < within, "{free:?} {flat:?}: {off}");
    }
}

/// 1 and 2 by turns in the four quarters of a column.
fn by_turns(c: V3) -> u32 {
    match beside(c.map(f64::abs)) {
        false => 0,
        true if c[0] * c[1] > 0.0 => 1,
        true => 2,
    }
}

/// Four wires, each the other way than its neighbours, without a flat side
/// that tells: the round side finds their field. Taken as that of two wires
/// it would be off by 1.3 %.
#[test]
fn four_wires_in_a_whole_room_are_told_by_their_field() {
    let whole = off(|far| {
        let (mesh, outside) = regions(far, [true, true, false], [None; 3], by_turns);
        let way = |t: usize| match mesh.region[t] {
            1 => Some((t as u32, [0.0, 0.0, 1.0])),
            2 => Some((t as u32, [0.0, 0.0, -1.0])),
            _ => None,
        };
        let model = MagneticModel {
            mesh: &mesh,
            materials: vec![MagneticMaterial::EMPTY; 3],
            windings: vec![Winding {
                name: "wires".into(),
                current: 1.0,
                turns: 1.0,
                density: (0..mesh.tets.len()).filter_map(way).collect(),
            }],
            outside,
        };
        let state = magnetic::solve(&model, &SolveOptions::default()).unwrap();
        assert!(state.remainder < 1e-8, "{}", state.remainder);
        state.inductance[0][0]
    });
    assert!(whole < 2e-4, "{whole}");
}

/// The same with charges, around a column and in a ball.
#[test]
fn four_charges_in_a_whole_room_are_told_by_their_field() {
    for free in [[true, true, false], [true; 3]] {
        let apart = off(|far| {
            // Earth in the middle, where the four leave no voltage: around a
            // column one has to be given.
            let own = |c: V3| match c.map(f64::abs) {
                [_, _, z] if free[2] && z > 1.0 => 0,
                [x, y, _] if x < 1.0 && y < 1.0 => 3,
                _ => by_turns(c),
            };
            let (mesh, outside) = regions(far, free, [None; 3], own);
            let charge = |region: u32, density: f64| Charge {
                name: "charge".into(),
                on: ChargeOn::Region { region, density },
            };
            let earth = Conductor {
                name: "earth".into(),
                on: ConductorOn {
                    regions: vec![3],
                    faces: Vec::new(),
                },
                drive: Drive::Voltage(0.0),
            };
            let model = ElectricModel {
                mesh: &mesh,
                permittivity: vec![Permittivity::Same(1.0); 4],
                conductors: vec![earth],
                charges: vec![charge(1, 1e-12), charge(2, -1e-12)],
                outside,
            };
            let state = electric::solve(&model, &SolveOptions::default());
            state.unwrap().energy
        });
        assert!(apart < 5e-4, "{free:?}: {apart}");
    }
}
