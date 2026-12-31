// SPDX-License-Identifier: AGPL-3.0-or-later
//! Forces at places on the skin, as grains or a liquid leave them on a wall,
//! and a pressure another computation left on it.

use crate::parts::*;
use glam::DVec3;
use kangal_analysis::structure::*;
use kangal_analysis::{Action, Hold};
use std::sync::Arc;

/// Pushes on many places of the top of a bracket bend it as the same force
/// spread over the face does, and are carried in full.
#[test]
fn many_small_pushes_are_one_load() {
    let solid = cuboid([0.0, 0.0, 0.0], [80.0, 20.0, 8.0]);
    let mut s = Structure {
        bodies: vec![body("Shelf", &solid, STEEL, 4.0)],
        ..Structure::default()
    };
    let root = flat(&s, 0, [0.0, 10.0, 4.0], [-1.0, 0.0, 0.0]);
    s.restraints = vec![hold(Hold::Clamp, vec![root])];
    let top = flat(&s, 0, [40.0, 10.0, 8.0], [0.0, 0.0, 1.0]);
    let even = Load::Faces {
        action: Action::Force(DVec3::NEG_Z * 100.0),
        faces: vec![top],
    };
    let mut forces = Vec::new();
    for i in 0..80 {
        for j in 0..20 {
            // A little off the face, as a drawn mesh is.
            let at = DVec3::new(f64::from(i) + 0.5, f64::from(j) + 0.5, 8.01);
            forces.push(PointForce {
                at,
                force: DVec3::NEG_Z * (100.0 / 1600.0),
            });
        }
    }
    let points = |forces: Vec<PointForce>| Load::Points {
        body: 0,
        forces: Arc::new(forces),
    };
    let want = run(&s, &[even]).unwrap().field;
    let got = run(&s, &[points(forces.clone())]).unwrap().field;
    let (want, got_most) = (want.max_displacement.value, got.max_displacement.value);
    near("the bending", got_most, want, 0.01);
    near("the reaction", got.reaction.z, 100.0, 1e-6);
    // What does not lie on the body is refused, not lost.
    forces[0].at.z = 40.0;
    let why = run(&s, &[points(forces)]).unwrap_err();
    assert!(format!("{why:?}").contains("Shelf"), "{why:?}");
}

/// A pressure brought in is a load of a single part as well, not only of
/// several bodies: the same pressure on the face bends it the same way.
#[test]
fn a_pressure_brought_in_loads_a_single_part() {
    let solid = cuboid([0.0, 0.0, 0.0], [80.0, 20.0, 8.0]);
    let mut s = Structure {
        bodies: vec![body("Shelf", &solid, STEEL, 4.0)],
        ..Structure::default()
    };
    let root = flat(&s, 0, [0.0, 10.0, 4.0], [-1.0, 0.0, 0.0]);
    s.restraints = vec![hold(Hold::Clamp, vec![root])];
    let top = flat(&s, 0, [40.0, 10.0, 8.0], [0.0, 0.0, 1.0]);
    let even = Load::Faces {
        action: Action::Pressure(0.1),
        faces: vec![top],
    };
    let corners = [[0.0, 0.0], [80.0, 0.0], [80.0, 20.0], [0.0, 20.0]];
    let brought = Load::Pressed(Arc::new(Pressed {
        nodes: corners.map(|[x, y]| DVec3::new(x, y, 8.0)).into(),
        triangles: vec![[0, 1, 2], [0, 2, 3]],
        pressure: vec![0.1; 4],
    }));
    let want = run(&s, &[even]).unwrap().field;
    let got = run(&s, &[brought]).unwrap().field;
    near("the reaction", got.reaction.z, 0.1 * 80.0 * 20.0, 1e-6);
    let most = |r: &kangal_analysis::StaticResult| r.max_displacement.value;
    near("the bending", most(&got), most(&want), 1e-6);
}
