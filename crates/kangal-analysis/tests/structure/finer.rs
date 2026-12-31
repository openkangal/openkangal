// SPDX-License-Identifier: AGPL-3.0-or-later
//! Meshes made finer by the error for studies beside the static one, against
//! closed forms (docs/design/error-estimate.md, "Shapes and states").

use crate::common::{plane_face, subtract};
use crate::parts::*;
use glam::DVec3;
use kangal_analysis::finer::{compute_finer, Ending, Finer, Followed, Judged, ToMesh};
use kangal_analysis::heat::*;
use kangal_analysis::structure::errors::{shape_errors, state_errors, State};
use kangal_analysis::structure::*;
use kangal_analysis::{
    compute_frequency, mesh, FrequencyCase, FrequencyResult, Hold, MeshSpec, Meshed, Refine,
    Restraint as Held,
};
use kangal_geom::brep::Solid;

fn falls<R>(found: &Finer<R>) {
    println!("on {:?}, {:?}", found.rounds, found.ending);
    let errors: Vec<f64> = found.rounds.iter().map(|r| r.error.unwrap()).collect();
    assert!(errors.windows(2).all(|w| w[1] < w[0]), "error: {errors:?}");
}

/// The heat through a bent conductor of one width with 100 K between its
/// ends, meshed with elements of `size` at first.
fn bend(size: f64, refine: Refine) -> Finer<HeatResult> {
    let solid = subtract(
        &cuboid([0.0; 3], [30.0, 30.0, 2.0]),
        &cuboid([10.0, 10.0, -1.0], [31.0, 31.0, 3.0]),
    );
    let face = |p, n| BodyFace {
        body: 0,
        face: plane_face(&solid, p, n),
    };
    let held = |name: &str, face, t: f64| HeatCondition {
        name: name.into(),
        faces: vec![face],
        action: FaceAction::Temperature(t.into()),
    };
    let material = HeatMaterial::new(50.0);
    let s = HeatStructure {
        bodies: vec![HeatPart {
            name: "Bend".into(),
            solid: &solid,
            material: material.clone(),
        }],
        conditions: vec![
            held("Hot", face([5.0, 30.0, 1.0], [0.0, 1.0, 0.0]), 400.0),
            held("Cold", face([30.0, 5.0, 1.0], [1.0, 0.0, 0.0]), 300.0),
        ],
        ..HeatStructure::default()
    };
    let spec = MeshSpec::of_size(size);
    let first = watched(|w| mesh(&solid, &spec, w)).unwrap();
    let to_mesh = [ToMesh {
        solid: &solid,
        spec: &spec,
    }];
    watched(|w| {
        compute_finer(&to_mesh, &[&first], refine, w, &mut |on, w| {
            let r = compute_heat_on(&s, on, w)?;
            let own = std::slice::from_ref(&material);
            let judged = Judged {
                errors: heat_errors(own, on, &[&r.temperature], &|| false),
                followed: vec![Followed::itself(r.flows.conditions[0])],
            };
            Ok((r, judged))
        })
    })
    .unwrap()
}

/// Its corner counts as 0.559 squares (conformal mapping), and the flux at the
/// inner corner has no end.
#[test]
fn heat_round_a_corner_settles_at_its_shape_factor() {
    let refine = Refine {
        target: 1.5,
        passes: 6,
        settles: Some(0.2),
        ..Refine::default()
    };
    let found = bend(8.0, refine);
    falls(&found);
    let exact = 50.0 * 2.0 * 100.0 / (2.0 * 2.0 + 0.559);
    near(
        "the heat",
        found.result.flows.conditions[0].abs(),
        exact,
        0.004,
    );
    // Finer only at the corner: evenly fine it would be many times as many.
    let last = found.rounds.last().unwrap();
    assert!(last.elements < 60_000, "error: {}", last.elements);
}

/// An evenly warm body has no error, whatever its temperature.
#[test]
fn an_even_temperature_is_exact() {
    let solid = cuboid([0.0; 3], [20.0, 10.0, 5.0]);
    let on = watched(|w| mesh(&solid, &MeshSpec::of_size(5.0), w)).unwrap();
    let warm = vec![350.0; on.nodes()];
    let own = [HeatMaterial::new(50.0)];
    let errors = heat_errors(&own, &[&on], &[&warm], &|| false).unwrap();
    assert_eq!(errors[0].percent(), 0.0);
    // Fields of another mesh are none of its own.
    assert!(heat_errors(&own, &[&on], &[&warm[1..]], &|| false).is_none());
}

fn frequencies(solid: &Solid, foot: usize, size: f64, refine: Refine) -> Finer<FrequencyResult> {
    let spec = MeshSpec::of_size(size);
    let case = FrequencyCase {
        solid,
        material: STEEL,
        density: 7850.0,
        mesh: spec.clone(),
        restraints: vec![Held {
            hold: Hold::Clamp,
            faces: vec![foot],
            narrow: Vec::new(),
        }],
        modes: 3,
    };
    let to_mesh = [ToMesh { solid, spec: &spec }];
    watched(|w| {
        let first = mesh(solid, &spec, w)?;
        compute_finer(&to_mesh, &[&first], refine, w, &mut |on, w| {
            let r = compute_frequency(on[0], &case, w)?;
            let shapes: Vec<&[DVec3]> = r.modes.iter().map(|m| &m.shape[..]).collect();
            let judged = Judged {
                errors: shape_errors(&[STEEL], on, &shapes, &|| false),
                followed: r
                    .modes
                    .iter()
                    .map(|m| Followed::itself(m.frequency))
                    .collect(),
            };
            Ok((r, judged))
        })
    })
    .unwrap()
}

/// A square plate held along one side: 3.49, 8.52 and 21.4 are the published
/// numbers for a Poisson's ratio of 0.3 (Leissa 1973), of a thin plate.
#[test]
fn a_clamped_plate_has_its_published_frequencies() {
    let (side, thick) = (100.0, 2.0);
    let solid = cuboid([0.0; 3], [side, side, thick]);
    let foot = plane_face(&solid, [0.0, 50.0, 1.0], [-1.0, 0.0, 0.0]);
    let refine = Refine {
        target: 8.0,
        passes: 4,
        settles: Some(0.5),
        ..Refine::default()
    };
    let found = frequencies(&solid, foot, 25.0, refine);
    falls(&found);
    let (e, nu) = (STEEL.young, STEEL.poisson);
    let stiff = e * thick.powi(3) / (12.0 * (1.0 - nu * nu));
    let unit = (stiff / (7850.0e-12 * thick)).sqrt() / (side * side) / std::f64::consts::TAU;
    for (m, k) in found.result.modes.iter().zip([3.49, 8.52, 21.4]) {
        near("a frequency", m.frequency, k * unit, 0.015);
    }
    // Too stiff a mesh gives too high a frequency.
    let values: Vec<f64> = found.rounds.iter().map(|r| r.value.unwrap()).collect();
    assert!(values.windows(2).all(|w| w[1] <= w[0] * (1.0 + 1e-6)));
}

/// In the straight legs of the bend the temperature falls evenly, so the
/// elements there may grow while those at the corner shrink.
#[test]
fn elements_grow_where_nothing_happens() {
    let refine = Refine {
        target: 1.0,
        passes: 2,
        coarser: Some(4.0),
        ..Refine::default()
    };
    let found = bend(1.5, refine);
    let [first, last] = &found.rounds[..] else {
        panic!("error: two meshes were wanted, not {:?}", found.rounds);
    };
    assert!(last.elements < first.elements, "error: {:?}", found.rounds);
}

#[test]
fn no_mesh_beyond_the_most_nodes_is_computed() {
    let solid = cuboid([0.0; 3], [120.0, 30.0, 30.0]);
    let foot = plane_face(&solid, [0.0, 15.0, 15.0], [-1.0, 0.0, 0.0]);
    let refine = Refine {
        target: 0.5,
        most_nodes: Some(10),
        ..Refine::default()
    };
    let found = frequencies(&solid, foot, 10.0, refine);
    assert_eq!(found.rounds.len(), 1);
    assert!(matches!(found.ending, Ending::TooMany(n) if n > found.rounds[0].nodes));
    assert!(found.meshes.is_empty());
}

/// The states of a linear case have the error of the static one; a body that
/// is only turned has none when large motions count.
#[test]
fn a_state_is_judged_like_the_static_case_it_is() {
    let solid = cuboid([0.0; 3], [60.0, 10.0, 6.0]);
    let mut s = Structure {
        bodies: vec![body("Bar", &solid, STEEL, 6.0)],
        ..Structure::default()
    };
    s.restraints = vec![hold(
        Hold::Clamp,
        vec![flat(&s, 0, [0.0, 5.0, 3.0], [-1.0, 0.0, 0.0])],
    )];
    let pull = [Load::Faces {
        action: kangal_analysis::Action::Force(DVec3::Z * -10.0),
        faces: vec![flat(&s, 0, [60.0, 5.0, 3.0], [1.0, 0.0, 0.0])],
    }];
    let on = watched(|w| mesh_structure(&s, w)).unwrap();
    let on: Vec<&Meshed> = on.iter().collect();
    let r = watched(|w| compute_structure_on(&s, &on, &pull, w)).unwrap();
    let judged = |displacement: &[DVec3], large| {
        let states = [State {
            times: 1.0,
            displacement,
        }];
        let errors = state_errors(&s, &on, &pull, &states, large, &|| false);
        errors.unwrap().unwrap().remove(0)
    };
    let own = judged(&r.field.displacement, false);
    near("the error", own.percent(), r.field.error.unwrap(), 1e-9);
    let quarter: Vec<DVec3> = (r.field.nodes.iter())
        .map(|p| DVec3::new(-p.y, p.x, p.z) - *p)
        .collect();
    let turned = judged(&quarter, true);
    // The energy of a true strain of 1 would be about the volume times E.
    assert!(turned.norm < 1e-6 * (STEEL.young * 3600.0).sqrt());
}
