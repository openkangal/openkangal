// SPDX-License-Identifier: AGPL-3.0-or-later
//! Drawn blocks through the whole way: mesh, faces, solution, skin.

use super::*;
use kangal_geom::geom::Frame;
use kangal_geom::primitive;

fn watched<T>(run: impl FnOnce(&mut Watch) -> T) -> T {
    run(&mut Watch {
        stage: &mut |_| true,
        stopped: || false,
    })
}

/// A block of `size` whose lowest corner is at `at`.
fn block(at: DVec3, size: DVec3) -> Solid {
    let frame = Frame {
        origin: at,
        ..Frame::WORLD
    };
    primitive::make_box(&frame, size.x, size.y, size.z).unwrap()
}

fn body<'a>(name: &str, solid: &'a Solid, size: f64) -> CoupledBody<'a> {
    CoupledBody {
        name: name.into(),
        solid,
        mesh: MeshSpec::of_size(size),
        restraints: Vec::new(),
        loads: Vec::new(),
    }
}

/// The face of `solid` that looks along `normal`.
fn face(solid: &Solid, normal: DVec3) -> usize {
    let looks = |f: &kangal_geom::brep::Face| {
        f.plane()
            .is_some_and(|p| p.x.cross(p.y).normalize().dot(normal) > 0.99)
    };
    solid.faces.iter().position(looks).unwrap()
}

const CERAMIC: Ceramic = Ceramic {
    compliance: [1.21e-5, -0.374e-5, -0.541e-5, 1.38e-5, 3.70e-5],
    charge: [-108e-9, 219e-9, 415e-9],
    permittivity: [1.06e-8, 0.977e-8],
};

#[test]
fn a_drawn_ceramic_strains_by_its_charge_constants() {
    let solid = block(DVec3::ZERO, DVec3::new(3.0, 2.0, 1.0));
    let electrode = |name: &str, normal, volts| PiezoElectrode {
        name: name.into(),
        on: vec![BodyFace {
            body: 0,
            face: face(&solid, normal),
        }],
        drive: Drive::Voltage(volts),
    };
    let case = PiezoCase {
        bodies: vec![body("Ceramic", &solid, 1.0)],
        made: vec![PiezoMade {
            elastic: [1.0, 0.0],
            density: 7550.0,
            loss: 0.0,
            ceramic: Some(PiezoCeramic {
                values: CERAMIC,
                axis: DVec3::Z,
                tangent: 0.0,
            }),
        }],
        electrodes: vec![
            electrode("Top", DVec3::Z, 100.0),
            electrode("Bottom", -DVec3::Z, 0.0),
        ],
    };
    let r = watched(|w| compute_piezo(&case, w)).unwrap();
    assert!((r.electrodes[0].2 / 5.862e-9 - 1.0).abs() < 1e-6);
    let long = |k: usize| {
        let of = |at: f64| {
            let own = r.skin.nodes.iter().zip(&r.moved);
            own.filter(|(p, _)| (p[k] - at).abs() < 1e-9)
                .map(|(_, u)| u[k])
                .next()
                .unwrap()
        };
        of([3.0, 2.0, 1.0][k]) - of(0.0)
    };
    assert!((long(2) / -2.19e-5 - 1.0).abs() < 1e-5, "{}", long(2));
    assert!((r.strongest - 100.0).abs() < 1e-6);
    assert!(r.von_mises.iter().all(|s| *s < 1e-5));
}

/// Two layers of ground share their nodes, so the water goes from one to the other.
#[test]
#[ignore = "known fault: docs/KNOWN-FAULTS.md, ground in two layers"]
fn water_leaves_through_the_layer_above() {
    let half = DVec3::new(200.0, 200.0, 200.0);
    let low = block(DVec3::ZERO, half);
    let high = block(DVec3::Z * 200.0, half);
    let ground = WetGround {
        young: 10.0,
        poisson: 0.25,
        lets: 0.1,
        storage: 1e-4,
        share: 1.0,
    };
    let around = [DVec3::X, -DVec3::X, DVec3::Y, -DVec3::Y];
    let slides = |solid: &Solid, more: Option<DVec3>| {
        let all = around.into_iter().chain(more);
        vec![Restraint {
            hold: Hold::Slide,
            faces: all.map(|n| face(solid, n)).collect(),
            narrow: Vec::new(),
        }]
    };
    let mut bodies = vec![body("Low", &low, 60.0), body("High", &high, 60.0)];
    bodies[0].restraints = slides(&low, Some(-DVec3::Z));
    bodies[1].restraints = slides(&high, None);
    let top = face(&high, DVec3::Z);
    bodies[1].loads = vec![Load {
        action: Action::Pressure(0.1),
        faces: vec![top],
    }];
    // H = 400 mm, until cv t / H² = 2: nearly done.
    let case = SettlingCase {
        bodies,
        ground: vec![ground; 2],
        drained: vec![BodyFace { body: 1, face: top }],
        end: 2.0 * 160_000.0 / ground.spreads(),
        steps: 20,
    };
    let r = watched(|w| compute_settling(&case, w)).unwrap();
    let done = 0.1 * 400.0 / 12.0;
    let last = r.course.last().unwrap();
    assert!((last[1] / done - 1.0).abs() < 0.02, "{last:?} for {done}");
    assert!(r.course[0][2] > 0.05 && last[2] < 0.002, "{:?}", r.course);
}
