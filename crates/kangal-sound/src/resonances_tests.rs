// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;
use crate::hand::{box_resonances, boxed, pipe_resonance, Ends};
use crate::Medium;
use kangal_linsolve::never;

fn air() -> Medium {
    Medium::new(1.2, 343.0)
}

#[test]
fn a_box_rings_at_its_known_frequencies() {
    let sides = [0.5, 0.4, 0.3];
    let mesh = boxed(sides, 0.07).to_tet10();
    let space = Space::of(&mesh, air(), &never).unwrap();
    let found = resonances(&space, &[], 6, &never).unwrap();
    let known = box_resonances(sides, 343.0, 6);
    for (found, known) in found.iter().zip(&known) {
        let off = (found.frequency / known - 1.0).abs();
        assert!(off < 2e-3, "{} for {known}", found.frequency);
        // From above, as in every method of this kind.
        assert!(found.frequency > known * (1.0 - 1e-9));
        let largest = found.pressure.iter().fold(0.0, |m: f64, p| m.max(p.abs()));
        assert!((largest - 1.0).abs() < 1e-12);
    }
    // The first shape is a cosine along the longest side.
    for (p, x) in found[0].pressure.iter().zip(&mesh.nodes) {
        let cosine = (std::f64::consts::PI * x[0] / 0.5).cos();
        assert!((p.abs() - cosine.abs()).abs() < 0.01);
    }
}

/// Three equal sides: every frequency comes as often as it should.
#[test]
fn a_cube_has_its_three_first_resonances_at_one_frequency() {
    let mesh = boxed([0.3; 3], 0.075).to_tet10();
    let space = Space::of(&mesh, air(), &never).unwrap();
    let found = resonances(&space, &[], 7, &never).unwrap();
    let known = box_resonances([0.3; 3], 343.0, 7);
    for (found, known) in found.iter().zip(&known) {
        assert!((found.frequency / known - 1.0).abs() < 5e-3);
    }
}

#[test]
fn an_open_end_makes_a_quarter_wave() {
    let mesh = boxed([1.0, 0.05, 0.05], 0.05);
    let space = Space::of(&mesh, air(), &never).unwrap();
    let mouth = space.nodes_on(space.faces("x1").unwrap());
    let found = resonances(&space, &mouth, 2, &never).unwrap();
    for (n, found) in found.iter().enumerate() {
        let known = pipe_resonance(1.0, 343.0, Ends::OneOpen, n + 1);
        assert!((found.frequency / known - 1.0).abs() < 5e-3);
        assert!(mouth.iter().all(|n| found.pressure[*n as usize] == 0.0));
    }
    let both: Vec<u32> = [mouth, space.nodes_on(space.faces("x0").unwrap())].concat();
    let found = resonances(&space, &both, 1, &never).unwrap();
    let known = pipe_resonance(1.0, 343.0, Ends::Alike, 1);
    assert!((found[0].frequency / known - 1.0).abs() < 5e-3);
}

/// Two spaces in one mesh, both closed: neither adds a resonance at zero.
#[test]
fn separate_spaces_ring_on_their_own() {
    let mut mesh = boxed([1.0, 0.1, 0.1], 0.1);
    let other = boxed([0.8, 0.1, 0.1], 0.1);
    let first = mesh.nodes.len() as u32;
    let moved = other.nodes.iter().map(|[x, y, z]| [*x, *y, z + 1.0]);
    mesh.nodes.extend(moved);
    let conn = other.blocks[0].conn.iter().map(|n| n + first);
    mesh.blocks[0].conn.extend(conn);
    let space = Space::of(&mesh, air(), &never).unwrap();
    let found = resonances(&space, &[], 2, &never).unwrap();
    for (found, length) in found.iter().zip([1.0, 0.8]) {
        let known = pipe_resonance(length, 343.0, Ends::Alike, 1);
        assert!((found.frequency / known - 1.0).abs() < 0.01);
    }
}

#[test]
fn a_node_that_is_not_there_is_refused() {
    let mesh = boxed([1.0; 3], 0.5);
    let space = Space::of(&mesh, air(), &never).unwrap();
    let found = resonances(&space, &[9999], 1, &never);
    assert!(matches!(found, Err(SoundError::BadReference(_))));
}
