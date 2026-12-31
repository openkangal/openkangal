// SPDX-License-Identifier: AGPL-3.0-or-later
//! Parts for the tests. Units: mm, N, s, t.

use kangal_fe::nonlinear::{Beyond, Hardening, Law};
use kangal_field::generate::{box_tet4, linspace};
use kangal_field::{Mesh, TET_FACES};
use kangal_impact::{run, Outcome, Study, Watch};

pub const YOUNG: f64 = 200_000.0;
pub const DENSITY: f64 = 8e-9;
/// Of a wave along a bar: sqrt(E / rho).
pub const SOUND: f64 = 5e6;

/// Without contraction, so a bar is one-dimensional.
pub fn elastic(poisson: f64) -> Law {
    Law::Elastic {
        young: YOUNG,
        poisson,
    }
}

pub fn flowing(stress: f64) -> Law {
    Law::Plastic {
        young: YOUNG,
        poisson: 0.3,
        hardening: Hardening::table(vec![[0.0, stress], [1.0, stress + 100.0]], Beyond::Hold),
    }
}

/// A bar along x from `from`, `length` long and `side` thick.
pub fn bar(from: f64, length: f64, side: f64, along: usize, across: usize) -> Mesh {
    let y = linspace(0.0, side, across);
    box_tet4(&linspace(from, from + length, along), &y, &y)
}

/// The outer faces whose corners all are in a node set.
pub fn faces(mesh: &Mesh, set: &str) -> Vec<(u32, u8)> {
    let own = &mesh.node_sets[set];
    let on = |&(e, f): &(usize, usize)| {
        let element = mesh.blocks[0].element(e);
        TET_FACES[f].iter().all(|&i| own.contains(&element[i]))
    };
    let all = mesh.boundary_faces(0).into_iter().filter(on);
    all.map(|(e, f)| (e as u32, f as u8)).collect()
}

/// The node nearest to a place.
pub fn node(mesh: &Mesh, at: [f64; 3]) -> u32 {
    let far = |x: &[f64; 3]| (0..3).map(|k| (x[k] - at[k]).powi(2)).sum::<f64>();
    let each = mesh.nodes.iter().enumerate();
    each.min_by(|a, b| far(a.1).total_cmp(&far(b.1)))
        .map_or(0, |n| n.0 as u32)
}

pub fn follow(study: &Study) -> Outcome {
    let mut watch = Watch {
        progress: &mut |_| true,
        stopped: &|| false,
    };
    run(study, &mut watch).expect("a sound study")
}

#[track_caller]
pub fn near(got: f64, want: f64, off: f64) {
    told("value", got, want);
    assert!(
        (got - want).abs() <= off * want.abs(),
        "{got} is not within {off} of {want}"
    );
}

/// Prints a number a test is about, for who reads its log.
pub fn told(what: &str, got: f64, want: f64) {
    println!("{what}: {got:.6e}, expected {want:.6e}");
}

/// The balance of the energy must hold within `most`.
#[track_caller]
pub fn balanced(out: &Outcome, most: f64) {
    let off = out.balance();
    println!("{off} after {} steps", out.steps);
    assert!(off.share() < most, "{off}");
}
