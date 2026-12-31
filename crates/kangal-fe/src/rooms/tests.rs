// SPDX-License-Identifier: AGPL-3.0-or-later
//! The laws of a room against closed forms, and skins that close or do not.
//! The numbers are those of a cylinder of 10000 mm², 200 mm long, under 0.6 MPa.

use super::*;
use kangal_field::generate::{box_tet4, linspace};
use kangal_field::Mesh;

const DRAWN: Closed = Closed {
    pressure: 0.6,
    volume: 2e6,
};

fn close(got: f64, want: f64, part: f64) {
    assert!((got - want).abs() <= part * want.abs(), "{got} not {want}");
}

/// 50 mm in and out: the push is `A (P - outside)`.
#[test]
fn a_gas_answers_with_its_exponent() {
    let push = |ratio: f64, volume: f64| {
        let own = Filling::Gas { ratio }.at(DRAWN, volume).unwrap();
        1e4 * (own.pressure - 0.1)
    };
    close(push(1.0, 1.5e6), 7000.0, 1e-9);
    close(push(1.0, 2.5e6), 3800.0, 1e-9);
    close(push(1.4, 1.5e6), 7975.641, 1e-6);
    close(push(1.4, 2.5e6), 3390.128, 1e-6);
    for (ratio, stiff) in [(1.0, 30.0), (1.4, 42.0)] {
        let own = Filling::Gas { ratio }.at(DRAWN, 2e6).unwrap();
        close(1e8 * own.firm, stiff, 1e-9);
    }
    assert!(Filling::Gas { ratio: 1.4 }.at(DRAWN, 0.0).is_none());
}

/// With next to no liquid it is the gas, with next to no gas the liquid, and
/// what it rises by is the slope of its pressure.
#[test]
fn liquid_and_gas_share_one_pressure() {
    let of = |liquid: f64| Filling::Both {
        ratio: 1.4,
        bulk: 2200.0,
        liquid,
    };
    let gas = Filling::Gas { ratio: 1.4 };
    let [mixed, alone] = [of(1e-9), gas].map(|f| f.at(DRAWN, 1.5e6).unwrap());
    close(mixed.pressure, alone.pressure, 1e-6);
    // Half full: the gas has 1e6 and gives all but what the liquid gives.
    let half = of(0.5).at(DRAWN, 1.5e6).unwrap();
    let wet = 1e6 * (1.0 - (half.pressure - 0.6) / 2200.0);
    let dry = 1e6 * (0.6f64 / half.pressure).powf(1.0 / 1.4);
    close(wet + dry, 1.5e6, 1e-9);
    let step = 10.0;
    let [less, more] = [-step, step].map(|d| of(0.5).at(DRAWN, 1.5e6 + d).unwrap().pressure);
    close((less - more) / (2.0 * step), half.firm, 1e-6);
    let full = of(1.0 - 1e-9).at(DRAWN, 1.999e6).unwrap();
    close(full.pressure, 0.6 + 2200.0 * 0.0005, 1e-4);
}

#[test]
fn a_filling_without_sense_is_refused() {
    assert!(Filling::Gas { ratio: 0.5 }.check().is_err());
    assert!(Filling::Liquid { bulk: 0.0 }.check().is_err());
    let full = Filling::Both {
        ratio: 1.4,
        bulk: 2200.0,
        liquid: 1.0,
    };
    assert!(full.check().is_err());
    assert!(Filling::Gas { ratio: 1.4 }.check().is_ok());
}

/// One litre through 1 mm², from 0.6 to 0.1 MPa: the time `V / (Cd A psi
/// sqrt(R T))` is 8.390827 s, and while the jet is as fast as sound the
/// pressure falls as `exp(-t / tau)` or `(1 + 0.2 t / tau)^-7`.
#[test]
fn a_room_empties_through_a_hole() {
    const TAU: f64 = 8.390827;
    let hole = Hole {
        area: 1.0,
        share: 0.6,
        warmth: 293.15,
        gas: 287.05,
    };
    let after = |ratio: f64, time: f64| {
        let mut gas = Gas::new(ratio, hole, 0.6, 1e6);
        close(gas.pressure(), 0.6, 1e-12);
        for _ in 0..1000 {
            assert!(gas.go_on(1e6, time / 1000.0, 0.1));
        }
        gas
    };
    let quick = after(1.4, 0.5 * TAU);
    close(quick.pressure() / 0.6, 0.51315812, 1e-6);
    close(quick.warmth(), 242.27273, 1e-6);
    let slow = after(1.0, TAU);
    close(slow.pressure() / 0.6, (-1.0f64).exp(), 1e-5);
    close(slow.warmth(), 293.15, 1e-12);
    close(slow.lost(), 1.0 - (-1.0f64).exp(), 1e-5);
    // In the end it stands at the pressure outside.
    close(after(1.0, 60.0 * TAU).pressure(), 0.1, 1e-2);
}

/// Without a way out, a volume that changes slowly follows `p V^1.4`.
#[test]
fn a_closed_hole_changes_nothing() {
    let hole = Hole {
        area: 1e-12,
        share: 0.6,
        warmth: 293.15,
        gas: 287.05,
    };
    let mut gas = Gas::new(1.4, hole, 0.6, 2e6);
    for i in 1..=2000 {
        assert!(gas.go_on(2e6 - 250.0 * f64::from(i), 1e-5, 0.1));
    }
    let law = Filling::Gas { ratio: 1.4 }.at(DRAWN, 1.5e6).unwrap();
    close(gas.pressure(), law.pressure, 1e-6);
}

/// The outside of a block from the origin.
fn block(size: f64) -> (Mesh, Vec<(u32, u8)>) {
    let side = linspace(0.0, size, 3);
    let mesh = box_tet4(&side, &side, &side);
    let faces = mesh.boundary_faces(0).into_iter();
    let faces = faces.map(|(e, f)| (e as u32, f as u8)).collect();
    (mesh, faces)
}

/// The same block with every element turned inside out: its faces look inward,
/// as those of a hollow do.
fn hollow(size: f64) -> (Mesh, Vec<(u32, u8)>) {
    let (mut mesh, _) = block(size);
    for one in mesh.blocks[0].conn.chunks_exact_mut(4) {
        one.swap(1, 2);
    }
    let faces = mesh.boundary_faces(0).into_iter();
    let faces = faces.map(|(e, f)| (e as u32, f as u8)).collect();
    (mesh, faces)
}

#[test]
fn a_hollow_has_a_volume_and_a_block_none() {
    let (mesh, faces) = hollow(10.0);
    let whole = Origin::of(&[&mesh], &[(0, faces.clone())], false).unwrap();
    close(whole.volume, 1000.0, 1e-12);
    let (solid, around) = block(10.0);
    let turned = Origin::of(&[&solid], &[(0, around)], false);
    assert_eq!(turned, Err(RoomFault::InsideOut));
    assert_eq!(Origin::of(&[&mesh], &[], false), Err(RoomFault::NoFaces));
    // Without the face at the bottom it is open there.
    let on = |&(e, f): &(u32, u8)| {
        let nodes = mesh.face_nodes(e as usize, f as usize).unwrap();
        nodes.iter().all(|n| mesh.nodes[*n as usize][2] == 0.0)
    };
    let open: Vec<_> = faces.into_iter().filter(|f| !on(f)).collect();
    let found = Origin::of(&[&mesh], &[(0, open.clone())], false);
    let Err(RoomFault::Open(at)) = found else {
        panic!("{found:?}")
    };
    assert_eq!(at[2], 0.0);
    // The plane z = 0 may be one of symmetry: the volume is that of the half.
    let half = Origin::of(&[&mesh], &[(0, open)], true).unwrap();
    close(half.volume, 1000.0, 1e-12);
    assert_eq!(half.at[2], 0.0);
}
