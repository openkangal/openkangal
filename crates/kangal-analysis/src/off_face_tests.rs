// SPDX-License-Identifier: AGPL-3.0-or-later
//! A shaft in a bore with nodes put on or off its face by hand.

use super::*;
use kangal_geom::geom::Frame;
use kangal_geom::primitive::make_cylinder;

const SHAFT: f64 = 20.0;

fn cylinder(radius: f64, from: f64, high: f64) -> Solid {
    let frame = Frame::new(DVec3::Z * from, DVec3::Z, DVec3::X).unwrap();
    make_cylinder(&frame, radius, high).unwrap()
}

/// A housing whose bore is `gap` wider than the shaft.
fn housing(gap: f64) -> Solid {
    let bore = cylinder(SHAFT + gap, -1.0, 10.0);
    let cut = kangal_geom::boolean::subtract(&cylinder(28.0, 0.0, 8.0), &bore).unwrap();
    cut.solid().unwrap().clone()
}

/// The bore of `solid` with three nodes on it, the last `inside` mm off.
fn nodes_of(solid: &Solid, radius: f64, inside: f64) -> Mesh {
    let is_bore =
        |f: &Surface| matches!(f, Surface::Cylinder(c) if (c.radius - radius).abs() < 1e-9);
    let bore = solid
        .faces
        .iter()
        .position(|f| is_bore(&f.surface))
        .unwrap();
    let mut mesh = Mesh {
        nodes: vec![
            [0.0, radius, 4.0],
            [radius, 0.0, 4.0],
            [inside - radius, 0.0, 4.0],
        ],
        ..Mesh::default()
    };
    mesh.node_sets
        .insert(crate::supports::set(bore), vec![0, 1, 2]);
    mesh
}

fn said(gap: f64, inside: f64, apart: &[[usize; 2]]) -> Vec<String> {
    let solids = [cylinder(SHAFT, 0.0, 8.0), housing(gap)];
    let meshes = [Mesh::default(), nodes_of(&solids[1], SHAFT + gap, inside)];
    let own = |i: usize, name| Own {
        name,
        solid: &solids[i],
        mesh: Some(&meshes[i]),
    };
    warnings(&[own(0, "Shaft"), own(1, "Housing")], apart)
}

#[test]
fn a_node_in_the_gap_is_told() {
    let all = said(0.01, 1.18, &[]);
    assert_eq!(all.len(), 1, "{all:?}");
    for part in [
        "of Housing on",
        "1 in all",
        "radius 20.010 mm",
        "(-20.0,",
        "up to 1.180 mm nearer to Shaft",
        "0.010 mm as drawn",
        "pushed apart",
    ] {
        assert!(all[0].contains(part), "{part}: {}", all[0]);
    }
    // A gap that is only narrower.
    let all = said(1.0, 0.2, &[]);
    assert_eq!(all.len(), 1, "{all:?}");
    assert!(all[0].contains("too early"), "{}", all[0]);
}

#[test]
fn what_does_no_harm_is_not_told() {
    // On the face; a small share of the gap; into the housing; joined.
    assert!(said(0.01, 0.0, &[]).is_empty());
    assert!(said(5.0, 0.2, &[]).is_empty());
    assert!(said(0.01, -0.5, &[]).is_empty());
    assert!(said(0.01, 1.18, &[[0, 1]]).is_empty());
}

/// Along the other body nothing comes nearer.
#[test]
fn a_node_that_moves_along_the_other_body_is_not_told() {
    let gap = 0.01;
    let solids = [housing(gap), cylinder(28.0, 8.0, 5.0)];
    let mut mesh = nodes_of(&solids[0], SHAFT + gap, 1.18);
    // On the rim, where the other one lies on top.
    mesh.nodes.iter_mut().for_each(|p| p[2] = 8.0);
    let own = |i: usize, mesh| Own {
        name: "",
        solid: &solids[i],
        mesh,
    };
    let empty = Mesh::default();
    let all = warnings(&[own(0, Some(&mesh)), own(1, Some(&empty))], &[]);
    assert!(all.is_empty(), "{all:?}");
}
