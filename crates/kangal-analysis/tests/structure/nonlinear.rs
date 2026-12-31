// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bodies that flow, joined to others that do not
//! (docs/design/nonlinear.md).

use crate::parts::{body, cuboid, flat, hold, joint, near, watched, STEEL};
use glam::DVec3;
use kangal_analysis::structure::nonlinear::{
    compute_free_shape_on, compute_nonlinear, Behaviour, Drawn, Ending, Hardening, Nonlinear,
    NonlinearResult, Stage,
};
use kangal_analysis::structure::{
    mesh_structure, Connector, FaceJoint, Joint, JointKind, Load, Structure,
};
use kangal_analysis::{Action, AnalysisError, Hold, Material, Meshed};

const YIELDING: f64 = 240.0;
const AREA: f64 = 100.0;

fn run(s: &Structure, loads: &[Load], how: &Nonlinear) -> Result<NonlinearResult, AnalysisError> {
    watched(|w| compute_nonlinear(s, loads, how, w, &mut |_| true))
}

/// A soft bar glued to a strong one, both 30 long and 10 square, pulled along
/// x past the yield stress of the first: the end goes by the elastic strain of
/// both and the plastic one of the first, and comes back by the elastic part.
#[test]
fn a_soft_bar_yields_behind_a_strong_one() {
    let solids = [
        cuboid([0.0; 3], [30.0, 10.0, 10.0]),
        cuboid([30.0, 0.0, 0.0], [60.0, 10.0, 10.0]),
    ];
    let mut s = Structure {
        bodies: vec![
            body("Soft", &solids[0], STEEL, 8.0),
            body("Strong", &solids[1], STEEL, 8.0),
        ],
        ..Structure::default()
    };
    let left = [flat(&s, 0, [0.0, 5.0, 5.0], [-1.0, 0.0, 0.0])];
    let side = [0, 1].map(|b| flat(&s, b, [30.0 * b as f64 + 15.0, 0.0, 5.0], [0.0, -1.0, 0.0]));
    let under = [0, 1].map(|b| flat(&s, b, [30.0 * b as f64 + 15.0, 5.0, 0.0], [0.0, 0.0, -1.0]));
    let end = flat(&s, 1, [60.0, 5.0, 5.0], [1.0, 0.0, 0.0]);
    let faces = [
        flat(&s, 0, [30.0, 5.0, 5.0], [1.0, 0.0, 0.0]),
        flat(&s, 1, [30.0, 5.0, 5.0], [-1.0, 0.0, 0.0]),
    ];
    for held in [left.to_vec(), side.to_vec(), under.to_vec()] {
        s.restraints.push(hold(Hold::Slide, held));
    }
    // Sliding: the soft bar gets thinner than the strong one.
    s.joints.push(joint(
        "Seam",
        vec![faces[0]],
        vec![faces[1]],
        FaceJoint::Sliding,
    ));
    let stress = 300.0;
    let loads = [Load::Faces {
        action: Action::Force(DVec3::new(stress * AREA, 0.0, 0.0)),
        faces: vec![end],
    }];
    let tangent = 10_000.0;
    let mut how = Nonlinear {
        behaviours: vec![
            Behaviour::Plastic(Hardening::bilinear(YIELDING, tangent, STEEL.young)),
            Behaviour::Elastic,
        ],
        stages: vec![Stage::all("Pull", 1, 1.0), Stage::all("Release", 1, 0.0)],
        watched: vec![(1, DVec3::new(60.0, 5.0, 5.0))],
        ..Nonlinear::default()
    };
    let out = run(&s, &loads, &how).unwrap();
    assert_eq!(out.ending, Ending::Complete);
    let elastic = 60.0 * stress / STEEL.young;
    let more = (stress - YIELDING) * (1.0 / tangent - 1.0 / STEEL.young);
    let end_after = |k: usize| out.history[out.steps[k].history].watched[0][0];
    near(
        "the end when pulled",
        end_after(0),
        elastic + 30.0 * more,
        1e-4,
    );
    near("the end when released", end_after(1), 30.0 * more, 1e-4);
    let pulled = &out.steps[0];
    near(
        "the reaction",
        pulled.field.reactions[0].force.x,
        -stress * AREA,
        1e-2,
    );
    let of = |b: usize| out.bodies[b].nodes.clone();
    assert!(pulled.plastic_strain[of(0)]
        .iter()
        .all(|e| (e - more).abs() < 1e-5));
    assert!(pulled.plastic_strain[of(1)].iter().all(|e| *e == 0.0));

    // A ball turns with the parts. The seam alone lets the soft bar get thinner
    // about its own middle; the ball keeps the middles of the faces together.
    s.joints.push(Joint {
        name: "Pin".into(),
        kind: JointKind::Connector(Connector::ball([vec![faces[0]], vec![faces[1]]])),
    });
    how.large = true;
    let out = run(&s, &loads, &how).unwrap();
    assert_eq!(out.ending, Ending::Complete);
    let ball = &out.steps[0].fastened.connectors[0];
    assert_eq!(ball.joint, 1);
    // Half of what the soft bar gets thinner, plastic strain at a constant volume.
    let thinner = 5.0 * 0.5 * more;
    let apart = ball.motion[1].hypot(ball.motion[2]);
    assert!(apart < 0.01 * thinner, "error: {apart} against {thinner}");
    assert!(ball.force[1].hypot(ball.force[2]) > 0.0);
    s.joints.pop();
    how.large = false;

    how.behaviours.pop();
    assert!(run(&s, &loads, &how).is_err());
}

/// A held strip that is drawn straight under a force across its end that keeps
/// its direction. The moment on it is `P (L - s)`, so without load it has the
/// slope `-(P / E I) (L s - s^2 / 2)`; its end is the sum of the cosines and
/// sines of that. The way there and back gives the drawn shape again.
#[test]
fn a_strip_that_its_load_makes_straight() {
    const LONG: f64 = 100.0;
    let solid = cuboid([0.0; 3], [LONG, 4.0, 4.0]);
    let soft = Material {
        young: 1000.0,
        poisson: 0.0,
    };
    let mut s = Structure {
        bodies: vec![body("Strip", &solid, soft, 2.0)],
        ..Structure::default()
    };
    let left = flat(&s, 0, [0.0, 2.0, 2.0], [-1.0, 0.0, 0.0]);
    s.restraints.push(hold(Hold::Clamp, vec![left]));
    let bends = 1000.0 * 4.0f64.powi(4) / 12.0;
    // The end leans by 0.3.
    let force = 0.6 * bends / LONG.powi(2);
    let loads = [Load::Faces {
        action: Action::Force(DVec3::new(0.0, 0.0, force)),
        faces: vec![flat(&s, 0, [LONG, 2.0, 2.0], [1.0, 0.0, 0.0])],
    }];
    let how = Nonlinear {
        behaviours: vec![Behaviour::Elastic],
        large: true,
        ..Nonlinear::default()
    };
    let drawn = Drawn {
        tolerance: 1e-3,
        ..Drawn::default()
    };
    let meshes = watched(|w| mesh_structure(&s, w)).unwrap();
    let on: Vec<&Meshed> = meshes.iter().collect();
    let found =
        watched(|w| compute_free_shape_on(&s, &on, &loads, (&how, &drawn), w, &mut |_| true))
            .unwrap();
    assert!(found.miss() <= 1e-3, "{:?}", found.misses);
    let steps = 2000;
    let (mut x, mut z) = (0.0, 0.0);
    for i in 0..steps {
        let at = LONG * (f64::from(i) + 0.5) / f64::from(steps);
        let slope = -force / bends * (LONG * at - 0.5 * at * at);
        x += slope.cos() * LONG / f64::from(steps);
        z += slope.sin() * LONG / f64::from(steps);
    }
    let places = meshes[0].places();
    let end = |p: &DVec3| p.distance(DVec3::new(LONG, 2.0, 2.0));
    let nodes = 0..places.len();
    let tip = nodes.min_by(|a, b| end(&places[*a]).total_cmp(&end(&places[*b])));
    let tip = tip.unwrap();
    // The node nearest the middle of the end rides on its section.
    let away = found.away[tip];
    assert!((away.z - z).abs() < 0.01 * z.abs(), "{away} for {z}");
    let shorter = x - LONG;
    assert!(
        (away.x - shorter).abs() < 0.02 * z.abs(),
        "{away} for {shorter}"
    );
    // Taking the displacement off once is not enough.
    assert!(
        found.misses[0] > 10.0 && found.misses[1] > 0.05,
        "{:?}",
        found.misses
    );
}
