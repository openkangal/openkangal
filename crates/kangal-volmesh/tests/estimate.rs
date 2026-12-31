// SPDX-License-Identifier: AGPL-3.0-or-later
//! The number of elements told before a mesh is made, against the mesh
//! (docs/design/mesh-sizing.md, "How many elements").

mod common;
#[allow(dead_code)] // Not every test needs every part.
#[path = "common/machine_parts.rs"]
mod machine_parts;

use common::{block, bracket, shaft};
use kangal_geom::brep::Solid;
use kangal_geom::geom::Frame;
use kangal_volmesh::{estimate, estimate_in_detail, mesh_solid, MeshOptions};
use machine_parts as part;

fn off(name: &str, s: &Solid, o: &MeshOptions) -> f64 {
    let told = estimate(s, o).unwrap() as f64;
    let made = mesh_solid(s, o).unwrap().stats.tets as f64;
    println!("on {name}: {told} told, {made} made, {:.2}", told / made);
    told / made
}

#[test]
fn the_number_told_is_near_the_number_made() {
    let usual = |h: f64| {
        let mut o = MeshOptions::new(h);
        o.sag = Some(0.16 * h);
        o.min_size = Some(h / 8.0);
        o.max_turn = std::f64::consts::FRAC_PI_4;
        o
    };
    let parts = [
        ("beam", block(100.0, 20.0, 10.0), 4.0),
        ("beam, fine", block(100.0, 20.0, 10.0), 2.0),
        ("bracket", bracket(), 4.0),
        ("shaft", shaft(), 4.0),
        ("flange", part::flange(), 6.0),
        ("housing", part::housing(), 5.0),
        ("cover", part::thin_cover(), 4.0),
        ("free form", part::free_form(), 5.0),
    ];
    let ratios = parts.map(|(name, s, h)| off(name, &s, &usual(h)));
    // So coarse that the mesher makes the round wall finer to hold its volume:
    // at 40 the chords would cut away a tenth of it.
    let bar = kangal_geom::primitive::make_cylinder(&Frame::WORLD, 50.0, 300.0).unwrap();
    let bars = [60.0, 40.0].map(|h| off(&format!("bar at {h}"), &bar, &usual(h)));
    assert!(bars.iter().all(|r| (0.6..1.6).contains(r)), "{bars:?}");
    for r in ratios {
        assert!((0.6..1.6).contains(&r), "{ratios:?}");
    }
}

/// The work does not follow the triangles, and what is told for a wall of
/// which elements across are asked is what is made.
#[test]
fn an_estimate_is_little_work() {
    let s = part::free_form();
    let told = estimate_in_detail(&s, &MeshOptions::new(5.0)).unwrap();
    println!("{told:?}");
    assert!(told.columns < 8000 + 40 * s.faces.len(), "{told:?}");
    assert!(told.curvatures < 500, "{told:?}");

    let mut o = MeshOptions::new(4.0);
    o.elements_across = Some(3);
    let ratio = off("plate, three across", &block(24.0, 16.0, 3.0), &o);
    assert!((0.5..2.0).contains(&ratio), "{ratio}");
}
