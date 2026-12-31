// SPDX-License-Identifier: AGPL-3.0-or-later
//! Faces held from a point, on them or away from them
//! (docs/design/analysis-options.md, "From a point").

use crate::parts::{body, cuboid, flat, hold, near, round_bar, run, same, watched, STEEL};
use glam::DVec3;
use kangal_analysis::structure::nonlinear::{
    compute_nonlinear, Behaviour, Ending, Nonlinear, Stage,
};
use kangal_analysis::structure::{
    compute_buckling_on, mesh_structure, BodyFace, BucklingCase, Connector, Joint, JointKind, Load,
    Motion, Structure, StructureResult,
};
use kangal_analysis::{Action, AnalysisError, Hold};

const DOWN: [f64; 3] = [0.0, 0.0, -1.0];
const UP: [f64; 3] = [0.0, 0.0, 1.0];

/// Six motions held but those named by `free`, along the axes of the space.
fn from_point(faces: Vec<BodyFace>, at: DVec3, motions: [Motion; 6]) -> Connector {
    Connector {
        ends: [faces, Vec::new()],
        at: Some(at),
        axis: DVec3::X,
        side: Some(DVec3::Y),
        motions,
        rigid: false,
        within: None,
    }
}

fn holding(s: &mut Structure, connector: Connector) {
    s.joints.push(Joint {
        name: "Point.1".into(),
        kind: JointKind::Connector(connector),
    });
}

fn refusal(r: Result<StructureResult, AnalysisError>) -> String {
    r.err().expect("refused").to_string()
}

/// A round shaft clamped at one end, the other turned by 0.01 rad about its
/// axis from a point: `T = G pi d^4 / 32 * angle / L` = 126 872.0 N·mm. A point
/// beside the axis whose place is left free gives the same.
#[test]
fn the_end_of_a_shaft_is_turned_by_an_angle() {
    let shaft = round_bar(10.0, 0.0, 100.0);
    let steel = kangal_analysis::Material {
        young: 210_000.0,
        poisson: 0.3,
    };
    for at in [DVec3::Z * 100.0, DVec3::new(30.0, -12.0, 140.0)] {
        let mut s = Structure {
            bodies: vec![body("Shaft", &shaft, steel, 4.0)],
            ..Structure::default()
        };
        let foot = flat(&s, 0, [0.0; 3], DOWN);
        s.restraints = vec![hold(Hold::Clamp, vec![foot])];
        let end = flat(&s, 0, [0.0, 0.0, 100.0], UP);
        let free = Motion::Free;
        // The ground goes the other way round the end.
        let motions = [free, free, free, free, free, Motion::Driven(-0.01)];
        holding(&mut s, from_point(vec![end], at, motions));
        let r = run(&s, &[]).unwrap();
        near("the torque", r.joints[0].moment.z, 126_872.0, 5e-3);
        assert!(r.joints[0].force.length() < 1.0, "{:?}", r.joints[0]);
        near("the turn", r.fastened.connectors[0].motion[5], -0.01, 1e-6);
    }
}

/// A bar held at one end by the mean motion of its face from a point far
/// away is under the even stress of a bar, and the point carries force and
/// moment; moved as one stiff piece the face cannot get narrower.
#[test]
fn a_point_holds_a_bar_and_leaves_its_face_free() {
    let bar = cuboid([0.0; 3], [10.0, 10.0, 40.0]);
    let (force, at) = (8_000.0, DVec3::new(50.0, 5.0, -100.0));
    let of = |rigid: bool| {
        let mut s = Structure {
            bodies: vec![body("Bar", &bar, STEEL, 5.0)],
            ..Structure::default()
        };
        let foot = flat(&s, 0, [5.0, 5.0, 0.0], DOWN);
        let connector = Connector {
            rigid,
            ..from_point(vec![foot], at, [Motion::Held; 6])
        };
        holding(&mut s, connector);
        let pull = Load::Faces {
            action: Action::Force(DVec3::Z * force),
            faces: vec![flat(&s, 0, [5.0, 5.0, 40.0], UP)],
        };
        run(&s, &[pull]).unwrap()
    };
    let r = of(false);
    near("the stress", r.field.max_von_mises.value, 80.0, 1e-5);
    let held = &r.joints[0];
    same("the force", held.force, DVec3::Z * -force, 0.1);
    // The pull acts 45 mm beside the point.
    let moment = -(DVec3::new(5.0, 5.0, 40.0) - at).cross(DVec3::Z * force);
    same("the moment", held.moment, moment, 1.0);
    // By how much the held face gets wider along x.
    let wider = |r: &StructureResult| {
        let all = r.field.nodes.iter().zip(&r.field.displacement);
        let foot = all.filter(|(p, _)| p.z.abs() < 1e-9);
        let side = |x: f64| {
            let own = foot.clone().filter(move |(p, _)| (p.x - x).abs() < 1e-9);
            let (sum, count) = own.fold((0.0, 0.0), |(s, n), (_, u)| (s + u.x, n + 1.0));
            sum / count
        };
        side(10.0) - side(0.0)
    };
    let narrower = -STEEL.poisson * 80.0 / STEEL.young * 10.0;
    near("the face gets narrower", wider(&r), narrower, 1e-3);
    let stiff = of(true);
    assert!(wider(&stiff).abs() < 1e-6 * narrower.abs());
    // The stress at its rim has no end with finer elements, so only that it is more.
    let most = stiff.field.max_von_mises.value;
    assert!(most > 81.0, "the stiff face hinders the sides: {most}");
}

/// The place and the reach have limits, said in words.
#[test]
fn a_point_too_far_or_beside_its_faces_is_refused() {
    let bar = cuboid([0.0; 3], [10.0, 10.0, 40.0]);
    let mut s = Structure {
        bodies: vec![body("Bar", &bar, STEEL, 5.0)],
        ..Structure::default()
    };
    let foot = flat(&s, 0, [5.0, 5.0, 0.0], DOWN);
    let far = DVec3::new(5.0, 5.0, -2_000.0);
    holding(&mut s, from_point(vec![foot], far, [Motion::Held; 6]));
    let why = refusal(run(&s, &[]));
    assert!(why.contains("Point.1") && why.contains("away"), "{why}");
    s.joints.clear();
    let beside = Connector {
        within: Some(3.0),
        ..from_point(vec![foot], DVec3::new(50.0, 5.0, 0.0), [Motion::Held; 6])
    };
    holding(&mut s, beside);
    let why = refusal(run(&s, &[]));
    assert!(why.contains("within 3.0 mm"), "{why}");
    // With the turning about Z left free it is not held.
    s.joints.clear();
    let mut motions = [Motion::Held; 6];
    motions[5] = Motion::Free;
    holding(&mut s, from_point(vec![foot], DVec3::ZERO, motions));
    assert!(run(&s, &[]).is_err());
}

/// A slender bar under a force that turns along with its end: `P L^2 / E I`
/// = 2 bends it by 0.573839 of its length and draws the end back by
/// 0.232638. A buckling study refuses such a load.
#[test]
fn a_force_turns_along_with_the_end_it_acts_on() {
    let (length, high) = (100.0, 2.0f64);
    let bar = cuboid([0.0; 3], [length, 4.0, high]);
    let mut s = Structure {
        bodies: vec![body("Strip", &bar, STEEL, 2.5)],
        ..Structure::default()
    };
    let foot = flat(&s, 0, [0.0, 2.0, 1.0], [-1.0, 0.0, 0.0]);
    s.restraints = vec![hold(Hold::Clamp, vec![foot])];
    let bending = STEEL.young * 4.0 * high.powi(3) / 12.0;
    let push = Load::Faces {
        action: Action::Remote {
            force: DVec3::Z * (2.0 * bending / (length * length)),
            moment: DVec3::ZERO,
            at: None,
            follows: true,
        },
        faces: vec![flat(&s, 0, [length, 2.0, 1.0], [1.0, 0.0, 0.0])],
    };
    let end = DVec3::new(length, 2.0, 1.0);
    let how = Nonlinear {
        large: true,
        stages: vec![Stage::all("Push", 1, 1.0)],
        watched: vec![(0, end)],
        behaviours: vec![Behaviour::Elastic],
        ..Nonlinear::default()
    };
    let loads = [push];
    let r = watched(|w| compute_nonlinear(&s, &loads, &how, w, &mut |_| true)).unwrap();
    assert_eq!(r.ending, Ending::Complete);
    let moved = r.history.last().unwrap().watched[0];
    near("across", moved[2], 0.573839 * length, 0.01);
    near("back", -moved[0], 0.232638 * length, 0.01);
    let refused = watched(|w| {
        let meshed = mesh_structure(&s, w)?;
        let on: Vec<_> = meshed.iter().collect();
        let case = BucklingCase {
            growing: loads.to_vec(),
            positive: 1,
            ..BucklingCase::default()
        };
        compute_buckling_on(&s, &on, &case, w)
    });
    let why = refused.err().expect("refused").to_string();
    assert!(why.contains("turns along"), "{why}");
}
