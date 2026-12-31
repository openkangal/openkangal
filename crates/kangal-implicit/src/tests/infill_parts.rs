// SPDX-License-Identifier: AGPL-3.0-or-later
//! Realistic parts (docs/design/implicit-core.md §7): a bracket with a solid
//! skin and gyroid infill, and a B-rep housing with a gyroid core. They print
//! their timing and triangle counts (`cargo test -- --nocapture`).

use super::brep::housing;
use crate::{mesh, BrepDistance, DistanceLeaf, Graph, MeshSpec, NodeId, Tape};
use glam::DVec3;
use std::f64::consts::FRAC_PI_2;
use std::sync::Arc;
use std::time::Instant;

/// An L-bracket inside 60 × 40 × 20 mm: a 6 mm base plate, a 6 mm upright
/// at the back, two triangular gussets, two mounting holes through the
/// base and one through the upright; edges rounded by 1 mm.
fn bracket(g: &mut Graph) -> NodeId {
    let base = g.rounded_box(DVec3::new(30.0, 20.0, 3.0), 1.0).unwrap();
    let base = g.translate(base, DVec3::new(30.0, 20.0, 3.0)).unwrap();
    let upright = g.rounded_box(DVec3::new(30.0, 3.0, 10.0), 1.0).unwrap();
    let upright = g.translate(upright, DVec3::new(30.0, 37.0, 10.0)).unwrap();
    // A gusset: the triangle (y 14..34, z 6..18) cut by the plane through
    // (y 14, z 6) and (y 34, z 18).
    let n = DVec3::new(0.0, -12.0, 20.0);
    let slope = g
        .half_space(n, n.normalize().dot(DVec3::new(0.0, 14.0, 6.0)))
        .unwrap();
    let mut gussets = Vec::new();
    for x in [10.0, 50.0] {
        let slab = g
            .cuboid_between(
                DVec3::new(x - 2.0, 14.0, 5.0),
                DVec3::new(x + 2.0, 35.0, 18.0),
            )
            .unwrap();
        gussets.push(g.intersection(slab, slope).unwrap());
    }
    let solid = g
        .union_all(&[base, upright, gussets[0], gussets[1]])
        .unwrap();
    let hole = g.cylinder(3.25, 20.0).unwrap();
    let left = g.translate(hole, DVec3::new(12.0, 8.0, 3.0)).unwrap();
    let right = g.translate(hole, DVec3::new(48.0, 8.0, 3.0)).unwrap();
    let bore = g.cylinder(4.0, 20.0).unwrap();
    let bore = g.rotate(bore, DVec3::X, FRAC_PI_2).unwrap();
    let bore = g.translate(bore, DVec3::new(30.0, 37.0, 13.0)).unwrap();
    let holes = g.union_all(&[left, right, bore]).unwrap();
    g.difference(solid, holes).unwrap()
}

/// `outer` with a solid skin of `skin` and a gyroid core.
fn skin_and_gyroid(g: &mut Graph, outer: NodeId, skin: f64, cell: f64, wall: f64) -> NodeId {
    let shell = g.shell(outer, skin).unwrap();
    let core = g.offset(outer, -skin).unwrap();
    let gyroid = g.gyroid(cell, wall).unwrap();
    let infill = g.intersection(core, gyroid).unwrap();
    g.union(shell, infill).unwrap()
}

#[test]
fn bracket_with_skin_and_gyroid_infill() {
    let mut g = Graph::new();
    let outer = bracket(&mut g);
    let part = skin_and_gyroid(&mut g, outer, 1.5, 6.0, 0.8);
    assert!(g.warnings().is_empty(), "{:?}", g.warnings());
    let t0 = Instant::now();
    let tape = Tape::new(&g, part).unwrap();
    let compile = t0.elapsed();
    let cell = 0.5;
    let spec = MeshSpec::new(DVec3::splat(-1.0), DVec3::new(61.0, 41.0, 21.0), cell);
    let t1 = Instant::now();
    let (m, stats) = mesh(&tape, &spec).unwrap();
    let time = t1.elapsed();
    let volume = m.volume();
    println!(
        "bracket 60x40x20, skin 1.5, gyroid 6/0.8, cell {cell}: {} triangles, {} vertices, \
         {} surface cells of {} octree nodes, {} corners, tape {} instructions, \
         compile {:.1?}, mesh {:.2?}, volume {volume:.0} mm3",
        stats.triangles,
        stats.vertices,
        stats.search.cells,
        stats.search.nodes,
        stats.corners,
        tape.len(),
        compile,
        time,
    );
    assert!(m.is_closed());
    // Lighter than the solid bracket, heavier than its skin alone.
    let solid = mesh(
        &Tape::new(&g, outer).unwrap(),
        &MeshSpec::new(spec.lo, spec.hi, 1.0),
    )
    .unwrap()
    .0
    .volume();
    let skin_node = g.shell(outer, 1.5).unwrap();
    let skin = mesh(
        &Tape::new(&g, skin_node).unwrap(),
        &MeshSpec::new(spec.lo, spec.hi, 0.5),
    )
    .unwrap()
    .0
    .volume();
    println!("  solid bracket {solid:.0} mm3, skin alone {skin:.0} mm3");
    assert!(
        volume < 0.9 * solid && volume > 1.05 * skin,
        "{volume} {solid} {skin}"
    );
    // The infill is there: at a point of the core inside a gyroid wall the
    // part is material, in a gyroid void it is not.
    let (mut wall, mut void) = (0, 0);
    let gy = g.gyroid(6.0, 0.8).unwrap();
    let gy = Tape::new(&g, gy).unwrap();
    let core = g.offset(outer, -1.5).unwrap();
    let core = Tape::new(&g, core).unwrap();
    let mut r = super::Rng::new(51);
    for _ in 0..2000 {
        let p = r.point(DVec3::new(2.0, 2.0, 2.0), DVec3::new(58.0, 38.0, 5.0));
        if core.eval(p) > -0.5 {
            continue;
        }
        let inside = tape.eval(p) < 0.0;
        assert_eq!(inside, gy.eval(p) < 0.0, "{p}");
        if inside {
            wall += 1;
        } else {
            void += 1;
        }
    }
    assert!(wall > 50 && void > 50, "{wall} {void}");
}

#[test]
fn brep_housing_minus_gyroid() {
    let solid = housing();
    let leaf = Arc::new(BrepDistance::new("housing", &solid).unwrap());
    let (lo, hi) = leaf.bounds().unwrap();
    let mut g = Graph::new();
    let h = g.leaf(leaf.clone());
    // Keep a 1.5 mm skin; remove the gyroid's voids from the core.
    let inner = g.offset(h, -1.5).unwrap();
    let gyroid = g.gyroid(5.0, 0.8).unwrap();
    let voids = g.difference(inner, gyroid).unwrap();
    let part = g.difference(h, voids).unwrap();
    let tape = Tape::new(&g, part).unwrap();
    let cell = 0.5;
    let spec = MeshSpec::new(lo, hi, cell);
    let t = Instant::now();
    let (m, stats) = mesh(&tape, &spec).unwrap();
    let time = t.elapsed();
    let volume = m.volume();
    // Housing 50 × 40 × 25, 5 mm walls and floor, a Ø12 hole in the floor.
    let full = 50.0 * 40.0 * 25.0 - 40.0 * 30.0 * 20.0 - std::f64::consts::PI * 36.0 * 5.0;
    println!(
        "B-rep housing minus gyroid, skin 1.5, gyroid 5/0.8, cell {cell}: {} triangles, \
         {} vertices, {} surface cells of {} octree nodes, {} corners, mesh {:.2?}, \
         volume {volume:.0} of {full:.0} mm3",
        stats.triangles,
        stats.vertices,
        stats.search.cells,
        stats.search.nodes,
        stats.corners,
        time,
    );
    assert!(m.is_closed());
    assert!(
        volume < 0.95 * full && volume > 0.5 * full,
        "{volume} of {full}"
    );
    // The housing's outer faces are kept: vertices lie on them to within
    // half a cell where the mesh meets the box sides.
    let mut on_side = 0;
    for p in &m.positions {
        if (p.x - 0.0).abs() < 0.01 * cell || (p.x - 50.0).abs() < 0.01 * cell {
            on_side += 1;
        }
    }
    let face_hits = m
        .positions
        .iter()
        .filter(|p| p.x.abs() < 0.5 * cell && p.y > 2.0 && p.y < 38.0 && p.z > 2.0 && p.z < 23.0)
        .count();
    assert!(
        face_hits > 100,
        "{face_hits} vertices on the x = 0 face ({on_side})"
    );
}
