// SPDX-License-Identifier: AGPL-3.0-or-later
//! A strip of plies as a shell on its lower face (docs/design/composites.md,
//! "A study takes over a layup"), against the bar of one material it is when all
//! fibres run along it.

#[path = "../../kangal-volmesh/tests/common/mod.rs"]
mod common;

use common::*;
use glam::DVec3;
use kangal_analysis::laid::{mesh_laid, middles, LaidShell, OnCell};
use kangal_analysis::thin::*;
use kangal_analysis::*;
use kangal_composite::failure::{Criterion, Mode};
use kangal_composite::{typical::typical, Stack, Surroundings};

const LONG: f64 = 100.0;
const WIDE: f64 = 20.0;
/// Sixteen layers of 0.125 mm.
const THICK: f64 = 2.0;
const FORCE: f64 = 1000.0;

#[test]
fn a_strip_of_plies_stretches_and_holds_as_its_fibres_do() {
    let solid = block(LONG, WIDE, THICK);
    let under = plane_face(&solid, [50.0, 10.0, 0.0], [0.0, 0.0, -1.0]);
    let over = plane_face(&solid, [50.0, 10.0, THICK], [0.0, 0.0, 1.0]);
    let held = plane_face(&solid, [0.0, 10.0, 1.0], [-1.0, 0.0, 0.0]);
    let pulled = plane_face(&solid, [LONG, 10.0, 1.0], [1.0, 0.0, 0.0]);
    let mut watch = Watch {
        stage: &mut |_| true,
        stopped: || false,
    };
    let mut mesh = mesh_laid(&solid, &[under], &MeshSpec::of_size(5.0), &mut watch).unwrap();
    // The elements look out of the solid, away from the plies.
    assert!(middles(&mesh).iter().all(|m| m.1.z < -0.999));
    let on = OnCell {
        stack: Stack::of(0, &[0.0; 16]),
        plies: (0..16).collect(),
        up: DVec3::Z,
        zero: DVec3::X,
    };
    let count = mesh.cells().len();
    let shell = LaidShell::lay(
        &mut mesh,
        &solid,
        (&[over][..], 0.0),
        vec![on; count],
        &typical(),
        &Surroundings::default(),
    )
    .unwrap();
    assert!(mesh.thickness().iter().all(|t| (t - THICK).abs() < 1e-9));
    let case = ThinCase {
        solid: &solid,
        wall: shell.wall(),
        restraints: vec![Restraint {
            faces: vec![held],
            narrow: Vec::new(),
            hold: Hold::Clamp,
        }],
        loads: vec![Load {
            faces: vec![pulled],
            action: Action::Force(DVec3::X * FORCE),
        }],
    };
    let r = compute_thin_on(&mesh, &case, &mut watch).unwrap();
    let (stress, ply) = (FORCE / (WIDE * THICK), &typical()[0]);
    let long = stress * LONG / ply.lamina.e1;
    let most = (r.field.displacement.iter()).fold(0.0f64, |most, d| most.max(d.x));
    assert!((most / long - 1.0).abs() < 0.02, "{most} for {long}");

    let found = shell
        .reserves(&r.model, &r.rest, None, 0, Criterion::LargestStress)
        .unwrap();
    let middle = (middles(&mesh).iter().enumerate())
        .min_by(|a, b| {
            let off = |m: &(DVec3, DVec3)| m.0.distance(DVec3::new(50.0, 10.0, 0.0));
            off(a.1).total_cmp(&off(b.1))
        })
        .unwrap()
        .0;
    let own = found[middle];
    assert_eq!(own.reserve.mode, Mode::FibrePull);
    let wanted = ply.strength.unwrap().pull1 / stress;
    let got = own.reserve.factor;
    assert!((got / wanted - 1.0).abs() < 0.01, "{got} for {wanted}");
}
