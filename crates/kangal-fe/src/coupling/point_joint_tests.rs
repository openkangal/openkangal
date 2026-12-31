// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of joints between points. Design:
//! `docs/design/mesh-connections.md`, "Joints between points".

use super::test_parts::{block, close, SOFT};
use super::vec3::{cross, V3};
use super::*;
use crate::Problem;

/// Two bars 10 x 2 x 2 along x with a gap of 2, the first clamped at its
/// start, each with a point linked to the end at the gap. `join` puts a joint
/// between the points (0 and 1); `force` and `moment` act on the second bar's
/// far end, at point 2.
fn bars(join: impl FnOnce(&Model) -> PointJoint, force: V3, moment: V3) -> Model {
    let mut model = Model::default();
    let first = block([0.0, -1.0, -1.0], [10.0, 1.0, 1.0], [5, 1, 1], true);
    let mut problem = Problem::new(SOFT);
    problem.restrain_set(&first, "x0", [true; 3], 0.0).unwrap();
    model.body("First", first, problem);
    let second = block([12.0, -1.0, -1.0], [22.0, 1.0, 1.0], [5, 1, 1], true);
    model.body("Second", second, Problem::new(SOFT));
    for (x, body, face) in [(10.0, 0, "x1"), (12.0, 1, "x0"), (22.0, 1, "x1")] {
        let point = model.point(Point::new(format!("At {x}"), [x, 0.0, 0.0]));
        model.links.push(Link {
            name: format!("Link at {x}"),
            point,
            face: FaceRef::new(body, face),
            kind: LinkKind::Spreading,
            zone: None,
        });
    }
    model.points[2].force = force;
    model.points[2].moment = moment;
    let joint = join(&model);
    model.joints.push(joint);
    model
}

const MIDDLE: V3 = [11.0, 0.0, 0.0];
const BOTH: (usize, Option<usize>) = (0, Some(1));

/// A fixed joint carries force and moment of the load, about its own place.
#[test]
fn a_fixed_joint_carries_everything() {
    let (force, moment) = ([3.0, -2.0, 1.0], [4.0, 5.0, -6.0]);
    let model = bars(|_| PointJoint::fixed("Joint", BOTH, MIDDLE), force, moment);
    let r = model.solve().unwrap();
    let got = r.joints[0];
    let arm = cross([11.0, 0.0, 0.0], force);
    let want = [0, 1, 2].map(|k| moment[k] + arm[k]);
    close([got.force[0], got.force[1], got.force[2]], force, 1e-8);
    close([got.force[3], got.force[4], got.force[5]], want, 1e-7);
    assert!(got.motion.iter().all(|m| m.abs() < 1e-9), "{got:?}");
}

/// A bushing turned in space gives way by force over stiffness along its own
/// axes, also where two motions go together.
#[test]
fn a_bushing_gives_way_along_its_axes() {
    let axis = [1.0, 2.0, 2.0];
    let model = bars(
        |_| {
            let mut out = PointJoint::new("Bushing", 0, Some(1), MIDDLE)
                .along(axis)
                .stiff([40.0, 20.0, 10.0, 300.0, 200.0, 100.0]);
            out.stiffness[2][5] = 15.0;
            out.stiffness[5][2] = 15.0;
            out
        },
        [3.0, 0.0, 0.0],
        [0.0; 3],
    );
    let r = model.solve().unwrap();
    let (joint, got) = (&model.joints[0], r.joints[0]);
    // The load along x passes through the middle: no moment.
    for (k, axis) in joint.axes.iter().enumerate() {
        assert!((got.force[k] - 3.0 * axis[0]).abs() < 1e-8);
        assert!(got.force[3 + k].abs() < 1e-7);
    }
    let own = |k: usize| -> f64 { (0..6).map(|j| joint.stiffness[k][j] * got.motion[j]).sum() };
    for k in 0..6 {
        assert!((own(k) - got.force[k]).abs() < 1e-7);
    }
    assert!((got.motion[0] - got.force[0] / 40.0).abs() < 1e-9);
    assert!(got.motion[5].abs() > 1e-3, "{got:?}");
}

/// The hinge turns under a moment about its axis until the spring beside it
/// holds, and passes everything else.
#[test]
fn a_hinge_turns_about_its_axis_only() {
    let mut model = bars(
        |_| PointJoint::hinge("Hinge", BOTH, MIDDLE, [0.0, 0.0, 1.0]),
        [0.0, 2.0, 0.5],
        [1.0, 0.0, 0.0],
    );
    let spring = PointJoint::new("Spring", 0, Some(1), MIDDLE)
        .along([0.0, 0.0, 1.0])
        .stiff([0.0, 0.0, 0.0, 500.0, 0.0, 0.0]);
    model.joints.push(spring);
    let r = model.solve().unwrap();
    let [hinge, spring] = [r.joints[0], r.joints[1]];
    let about = 2.0 * 11.0;
    assert!(hinge.force[3].abs() < 1e-8 && (spring.force[3] - about).abs() < 1e-7);
    assert!((hinge.motion[3] - about / 500.0).abs() < 1e-9);
    let held = [0, 1, 2, 4, 5].map(|k| hinge.motion[k].abs());
    assert!(held.iter().all(|m| *m < 1e-9), "{hinge:?}");
    assert!((hinge.force[0] - 0.5).abs() < 1e-8);
}

/// Without the spring the second bar turns freely, and that is said.
#[test]
fn a_mechanism_that_can_move_is_refused() {
    for joint in [
        PointJoint::hinge("Hinge", BOTH, MIDDLE, [0.0, 0.0, 1.0]),
        PointJoint::ball("Ball", BOTH, MIDDLE),
        PointJoint::slider("Slider", BOTH, MIDDLE, [1.0, 0.0, 0.0]),
        PointJoint::sleeve("Sleeve", BOTH, MIDDLE, [1.0, 0.0, 0.0]),
    ] {
        let model = bars(|_| joint, [1.0, 1.0, 1.0], [0.0; 3]);
        let refused = model.solve();
        assert!(matches!(refused, Err(CouplingError::Loose(_))));
    }
}

/// A stretched spring between two places pulls both ends together; a driven
/// slider gets the motion it is given.
#[test]
fn a_tight_spring_and_a_driven_slider() {
    let spring = |m: &Model| PointJoint::spring("Spring", [0, 1], &m.points, 50.0, 6.0).unwrap();
    let mut model = bars(spring, [0.0; 3], [0.0; 3]);
    let mut slider = PointJoint::slider("Slider", BOTH, MIDDLE, [1.0, 0.0, 0.0]);
    slider.held[0] = Some(-0.02);
    model.joints.push(slider);
    let r = model.solve().unwrap();
    assert!((r.joints[0].force[0] - (6.0 - 0.02 * 50.0)).abs() < 1e-8);
    assert!((r.joints[1].motion[0] + 0.02).abs() < 1e-10);
    // Nothing else pulls, so what drives the slider pushes back.
    assert!((r.joints[0].force[0] + r.joints[1].force[0]).abs() < 1e-7);
}

#[test]
fn a_stiffness_that_would_give_energy_is_refused() {
    let with = |change: &dyn Fn(&mut PointJoint)| {
        let mut joint = PointJoint::new("Bushing", 0, Some(1), MIDDLE).stiff([10.0; 6]);
        change(&mut joint);
        bars(|_| joint, [1.0, 0.0, 0.0], [0.0; 3]).solve()
    };
    assert!(with(&|_| {}).is_ok());
    let cases: [&dyn Fn(&mut PointJoint); 4] = [
        &|j| j.stiffness[0][1] = 5.0,
        &|j| (j.stiffness[0][1], j.stiffness[1][0]) = (12.0, 12.0),
        &|j| j.axes[0] = [1.0, 0.1, 0.0],
        &|j| j.to = Some(9),
    ];
    for change in cases {
        assert!(matches!(with(change), Err(CouplingError::BadReference(_))));
    }
}
