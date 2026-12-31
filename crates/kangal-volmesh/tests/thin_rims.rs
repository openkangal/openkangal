// SPDX-License-Identifier: AGPL-3.0-or-later
//! Thin rims with coarse elements (docs/design/mesher-robustness.md,
//! "Points beside curved edges"): the points of the flat rim must not end up
//! in the hole when its edge is split on the exact circle.

mod common;

use common::*;
use glam::DVec3;
use kangal_geom::brep::Solid;
use kangal_geom::geom::Frame;
use kangal_geom::primitive::make_cylinder;
use kangal_volmesh::{mesh_solid, MeshOptions};

/// A cup of outer radius 22 and height 20 with a wall and a floor of `wall`.
fn cup(wall: f64) -> Solid {
    let at = |z: f64| Frame::new(DVec3::Z * z, DVec3::Z, DVec3::X).unwrap();
    let body = make_cylinder(&at(0.0), 22.0, 20.0).unwrap();
    let room = make_cylinder(&at(wall), 22.0 - wall, 20.0).unwrap();
    subtract(&body, &room)
}

#[test]
fn cups_with_thin_walls_mesh_as_asked_for_at_coarse_sizes() {
    for wall in [3.0, 1.5, 0.8] {
        let s = cup(wall);
        for size in [30.0, 20.0, 12.0, 6.0] {
            let mut o = MeshOptions::new(size);
            o.sag = Some(0.16 * size);
            o.min_size = Some(size / 8.0);
            o.max_turn = std::f64::consts::FRAC_PI_4;
            let vm = mesh_solid(&s, &o).unwrap_or_else(|e| panic!("{wall} at {size}: {e}"));
            report(&format!("cup {wall} at {size}"), &s, &vm);
            check_mesh(&s, &vm);
            let v = kangal_volmesh::quality::volume(&vm.mesh);
            assert!(rel(v, brep_volume(&s)) < 0.03, "{wall} at {size}: {v}");
            let again = vm.stats.notes.iter().find(|n| n.starts_with("meshed "));
            assert_eq!(again, None, "{wall} at {size}");
        }
    }
}
