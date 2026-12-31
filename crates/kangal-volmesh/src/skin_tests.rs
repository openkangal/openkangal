// SPDX-License-Identifier: AGPL-3.0-or-later
//! Unit tests of `skin`.

use super::*;
use crate::MeshOptions;
use kangal_geom::boolean::subtract;
use kangal_geom::brep::Solid;
use kangal_geom::geom::Frame;
use kangal_geom::primitive::make_cylinder;

/// The end of a hub: 13 mm around a bore of 6 mm.
fn hub() -> Solid {
    let at = |z: f64| Frame::new(DVec3::Z * z, DVec3::Z, DVec3::X).unwrap();
    let round = make_cylinder(&at(0.0), 6.5, 4.0).unwrap();
    let bore = make_cylinder(&at(-1.0), 3.0, 6.0).unwrap();
    let cut = subtract(&round, &bore).unwrap();
    cut.solid().unwrap().clone()
}

/// The first skin of a part with many edges is made Delaunay everywhere, not only
/// where the work begins. A long edge left across a flat ring, a thousandth beside its
/// bore, gave points there that no tetrahedron had room for.
#[test]
fn every_edge_of_a_large_skin_is_made_delaunay() {
    let solid = hub();
    let options = MeshOptions::new(0.02);
    let mut m = Mesher::new(&solid, &options).unwrap();
    m.build_skin().unwrap();
    let mut all: Vec<(u32, u32)> = m.edges.keys().copied().collect();
    all.sort_unstable();
    assert!(all.len() > 15_000, "{} edges", all.len());
    m.legalize(all);
    let mut left: Vec<(u32, u32)> = m.edges.keys().copied().collect();
    left.sort_unstable();
    left.retain(|&(a, b)| {
        let face = m.subs[m.edges[&(a, b)][0] as usize].face;
        matches!(solid.faces[face as usize].surface, Surface::Plane(_))
    });
    let still = left
        .iter()
        .filter(|e| m.try_flip(e.0, e.1, false).is_some());
    assert_eq!(still.count(), 0, "of {} edges on flat faces", left.len());
}
