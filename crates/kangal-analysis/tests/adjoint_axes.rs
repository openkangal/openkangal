// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the adjoint says of a body whose material has axes, straight and round
//! a line, against bodies drawn, meshed and solved with another height
//! (docs/design/adjoint.md, "Axes of the material").

#[path = "../../kangal-volmesh/tests/common/mod.rs"]
mod common;

use common::*;
use glam::DVec3;
use kangal_analysis::adjoint::{follow_joined, Followed};
use kangal_analysis::structure::{
    compute_structure_on, mesh_structure, Body, BodyFace, ByPlace, MaterialState, StateAt,
    Structure, Warmth,
};
use kangal_analysis::*;
use kangal_geom::brep::Solid;
use std::sync::Arc;

const LONG: f64 = 60.0;

fn watched<T>(run: impl FnOnce(&mut Watch) -> T) -> T {
    run(&mut Watch {
        stage: &mut |_| true,
        stopped: || false,
    })
}

/// Stiff along 1, MPa; it grows by `strain` along its axes.
fn law(axes: MaterialAxes, strain: [f64; 3]) -> Arc<ByPlace> {
    let mut stiffness = [[0.0; 6]; 6];
    stiffness[0] = [40_000.0, 4_000.0, 4_000.0, 0.0, 0.0, 0.0];
    stiffness[1] = [4_000.0, 11_000.0, 5_000.0, 0.0, 0.0, 0.0];
    stiffness[2] = [4_000.0, 5_000.0, 11_000.0, 0.0, 0.0, 0.0];
    stiffness[3][3] = 3_000.0;
    stiffness[4][4] = 4_500.0;
    stiffness[5][5] = 4_500.0;
    let state: StateAt = Arc::new(move |_| Ok(MaterialState { stiffness, strain }));
    Arc::new(ByPlace::new(axes, state, Warmth::Even(293.15)))
}

/// A bar held at its left end and bent down at the other.
fn bar<'a>(solid: &'a Solid, law: &Arc<ByPlace>) -> (Structure<'a>, Vec<structure::Load>) {
    let face = |x: f64, n: f64| BodyFace {
        body: 0,
        face: plane_face(solid, [x, 0.0, 0.0], [n, 0.0, 0.0]),
    };
    let structure = Structure {
        bodies: vec![Body {
            name: "bar".into(),
            solid,
            material: Material {
                young: 15_000.0,
                poisson: 0.3,
            },
            by_place: Some(law.clone()),
            density: None,
            expansion: None,
            mesh: MeshSpec::of_size(3.0),
        }],
        restraints: vec![structure::Restraint {
            hold: Hold::Clamp,
            faces: vec![face(0.0, -1.0)],
            narrow: Vec::new(),
        }],
        ..Structure::default()
    };
    let loads = vec![structure::Load::Faces {
        action: Action::Force(DVec3::new(400.0, 0.0, -60.0)),
        faces: vec![face(LONG, 1.0)],
    }];
    (structure, loads)
}

#[test]
fn a_bar_with_axes_follows_its_height() {
    let straight = MaterialAxes::new(Axes::Part, 0, 25.0).unwrap();
    // About a line across, far below: the fibres are arcs through the bar.
    let about = Axes::Around {
        point: DVec3::new(30.0, 0.0, -40.0),
        direction: DVec3::Y,
    };
    let round = MaterialAxes::new(about, 1, 90.0).unwrap();
    let grows = [1e-4, 6e-4, 6e-4];
    for (axes, strain) in [(straight, grows), (round, [0.0; 3])] {
        let law = law(axes, strain);
        let value = |height: f64| {
            let solid = block(LONG, 8.0, height);
            let (s, loads) = bar(&solid, &law);
            let r = watched(|w| {
                let meshed = mesh_structure(&s, w)?;
                compute_structure_on(&s, &[&meshed[0]], &loads, w)
            });
            r.unwrap().field.max_displacement.value
        };
        let solid = block(LONG, 8.0, 6.0);
        let (s, loads) = bar(&solid, &law);
        let told = watched(|w| {
            let meshed = mesh_structure(&s, w)?;
            follow_joined(&s, &[&meshed[0]], &loads, Followed::Displacement(None), w)
        })
        .unwrap();
        let now = value(6.0);
        assert!(
            (told.value / now - 1.0).abs() < 1e-3,
            "{} {now}",
            told.value
        );
        let top = plane_face(&solid, [0.0, 0.0, 6.0], [0.0, 0.0, 1.0]) as u32;
        let slope = told.change(|i| f64::from(u8::from(told.pieces[i].face == top)));
        for h in [0.6, 0.4, 0.2] {
            let seen = (value(6.0 + h) - value(6.0 - h)) / (2.0 * h);
            assert!(
                (slope / seen - 1.0).abs() < 0.06,
                "{slope} for {seen} at {h}"
            );
        }
    }
}

/// What is not followed is said.
#[test]
fn warm_axes_round_a_line_are_refused() {
    let about = Axes::Around {
        point: DVec3::ZERO,
        direction: DVec3::Y,
    };
    let law = law(MaterialAxes::new(about, 1, 0.0).unwrap(), [1e-4, 0.0, 0.0]);
    let solid = block(LONG, 8.0, 6.0);
    let (s, loads) = bar(&solid, &law);
    let told = watched(|w| {
        let meshed = mesh_structure(&s, w)?;
        follow_joined(&s, &[&meshed[0]], &loads, Followed::Compliance, w)
    });
    let why = told.unwrap_err().to_string();
    assert!(why.contains("round a line"), "{why}");
}
