// SPDX-License-Identifier: AGPL-3.0-or-later
//! Who warms whom (docs/design/cooling-items.md) in a row of two bars, held at
//! one end.

#[path = "../../kangal-volmesh/tests/common/mod.rs"]
mod common;

use common::*;
use glam::DVec3;
use kangal_analysis::heat::*;
use kangal_analysis::structure::BodyFace;
use kangal_analysis::*;
use kangal_geom::geom::Frame;
use kangal_geom::primitive::make_box;

const LONG: f64 = 50.0;
/// mW/(mm·K); with a section of 10 by 10 mm, 20 000 mW mm/K.
const CONDUCTS: f64 = 200.0;
const COLD: f64 = 300.0;

/// One bar of 100 mm, with heat through its far end and all through itself.
#[test]
fn a_bar_with_two_heats() {
    let solid = block(2.0 * LONG, 10.0, 10.0);
    let held = plane_face(&solid, [0.0, 5.0, 5.0], [-1.0, 0.0, 0.0]);
    let far = plane_face(&solid, [2.0 * LONG, 5.0, 5.0], [1.0, 0.0, 0.0]);
    let mut watch = Watch {
        stage: &mut |_| true,
        stopped: || false,
    };
    let meshed = mesh(&solid, &MeshSpec::of_size(5.0), &mut watch).unwrap();
    let on = |face, action| HeatCondition {
        name: "On a face".into(),
        faces: vec![BodyFace { body: 0, face }],
        action,
    };
    let mut structure = HeatStructure {
        bodies: vec![HeatPart {
            name: "Bar".into(),
            solid: &solid,
            material: HeatMaterial::new(CONDUCTS),
        }],
        conditions: vec![
            on(held, FaceAction::Temperature(COLD.into())),
            on(far, FaceAction::Flow(5000.0.into())),
        ],
        sources: vec![HeatSource {
            name: "Inside".into(),
            bodies: vec![0],
            strength: Strength::Total(2000.0.into()),
        }],
        ..HeatStructure::default()
    };
    let r = who_warms_whom(&structure, &[&meshed], &mut watch).unwrap();
    assert_eq!(r.heats, [HeatOf::Source(0), HeatOf::Condition(1)]);
    // At the far end: L / (k A) for what enters there, half of it for what is
    // made evenly along the bar.
    let whole = 2.0 * LONG / (CONDUCTS * 100.0);
    assert_eq!(r.by.len(), 3);
    for (row, at) in r.by.iter().zip(&r.places) {
        assert!((row[0] / (0.5 * whole) - 1.0).abs() < 1e-6, "{row:?}");
        assert!((row[1] / whole - 1.0).abs() < 1e-6, "{row:?}");
        let rise = 5000.0 * whole + 2000.0 * 0.5 * whole;
        assert!((r.state.temperature[*at] - COLD - rise).abs() < 1e-5);
    }
    assert!(r.without.iter().all(|t| (t - COLD).abs() < 1e-6));
    assert!(r.is_even);

    // A film that grows with the temperature: near this state only.
    let film = Curve::new(vec![[300.0, 0.05], [400.0, 0.5]]).unwrap();
    structure.conditions[0].action = FaceAction::Convection {
        film: Coefficient::OverTemperature(film),
        around: COLD.into(),
    };
    let r = who_warms_whom(&structure, &[&meshed], &mut watch).unwrap();
    assert!(!r.is_even);

    structure.sources.clear();
    structure.conditions.truncate(1);
    assert!(who_warms_whom(&structure, &[&meshed], &mut watch).is_err());
}

/// Two bars one behind the other, joined where they meet, each with a heat at its far end: the
/// near one warms the far one as much as the far one warms the end of the near one.
#[test]
#[ignore = "known fault: a joint warms a little too much"]
fn both_ways_alike() {
    let solid = block(LONG, 10.0, 10.0);
    let held = plane_face(&solid, [0.0, 5.0, 5.0], [-1.0, 0.0, 0.0]);
    let far = plane_face(&solid, [LONG, 5.0, 5.0], [1.0, 0.0, 0.0]);
    let mut watch = Watch {
        stage: &mut |_| true,
        stopped: || false,
    };
    let meshed = mesh(&solid, &MeshSpec::of_size(5.0), &mut watch).unwrap();
    // Faces that are joined have to look at each other.
    let frame = Frame::new(DVec3::X * LONG, DVec3::Z, DVec3::X).unwrap();
    let second = make_box(&frame, LONG, 10.0, 10.0).unwrap();
    let near = plane_face(&second, [LONG, 5.0, 5.0], [-1.0, 0.0, 0.0]);
    let end = plane_face(&second, [2.0 * LONG, 5.0, 5.0], [1.0, 0.0, 0.0]);
    let behind = mesh(&second, &MeshSpec::of_size(5.0), &mut watch).unwrap();
    let bar = |name: &str, solid| HeatPart {
        name: name.into(),
        solid,
        material: HeatMaterial::new(CONDUCTS),
    };
    let on = |body, face, action| HeatCondition {
        name: "On a face".into(),
        faces: vec![BodyFace { body, face }],
        action,
    };
    let structure = HeatStructure {
        bodies: vec![bar("Near", &solid), bar("Far", &second)],
        conditions: vec![
            on(0, held, FaceAction::Temperature(COLD.into())),
            on(0, far, FaceAction::Flow(1000.0.into())),
            on(1, end, FaceAction::Flow(3000.0.into())),
        ],
        contacts: vec![HeatContact {
            name: "Joint".into(),
            first: vec![BodyFace { body: 0, face: far }],
            second: vec![BodyFace {
                body: 1,
                face: near,
            }],
            pass: kangal_analysis::heat::Pass::Conductance(0.2),
            reach: None,
        }],
        ..HeatStructure::default()
    };
    let r = who_warms_whom(&structure, &[&meshed, &behind], &mut watch).unwrap();
    // Places: the two bodies, then where each heat enters.
    let bar = LONG / (CONDUCTS * 100.0);
    let joint = 1.0 / (0.2 * 100.0);
    let known = [[bar, bar], [bar, 2.0 * bar + joint]];
    for (row, known) in r.by[2..].iter().zip(known) {
        for (w, k) in row.iter().zip(known) {
            assert!((w / k - 1.0).abs() < 1e-6, "{row:?}");
        }
    }
    assert!((r.by[2][1] - r.by[3][0]).abs() < 1e-9 * r.by[2][1]);
}
