// SPDX-License-Identifier: AGPL-3.0-or-later
//! Springs and rigid joints between bodies (docs/design/impact.md, "Links").

use crate::parts::*;
use kangal_impact::{Body, Link, LinkBreak, LinkEnd, LinkLaw, Settings, Spin, Study};

/// Two blocks of 10 with 10 between them, along x.
fn blocks(until: f64) -> Study {
    let body = |name, from| {
        let mesh = bar(from, 10.0, 10.0, 2, 2);
        Body::new(name, mesh, elastic(0.3), DENSITY)
    };
    let mut settings = Settings::until(until);
    settings.samples = 400;
    settings.frames = 1;
    settings.threads = Some(1);
    Study::new(vec![body("left", 0.0), body("right", 20.0)], settings)
}

/// Holds on to the faces that look at each other.
fn linked(study: &mut Study, at: [[f64; 3]; 2], law: LinkLaw) {
    let end = |body: usize, set: &str| LinkEnd {
        body,
        nodes: study.bodies[body].mesh.node_sets[set].clone(),
    };
    let link = Link {
        from: end(0, "x1"),
        to: Some(end(1, "x0")),
        at,
        law,
        tension: None,
        breaks: None,
    };
    study.links.push(link);
}

const MASS: f64 = DENSITY * 1000.0;

/// Thrown apart, two masses on a spring: the pull is greatest after a quarter
/// of a swing, `v sqrt(k m / 2)`, and nothing but the spring acts on them.
#[test]
fn a_strut_pulls_two_blocks_back() {
    let (stiffness, speed) = (200.0, 1000.0);
    let swing = (0.5 * MASS / stiffness).sqrt();
    let mut study = blocks(2.0 * swing);
    study.bodies[1].velocity = [speed, 0.0, 0.0];
    let at = [[10.0, 5.0, 5.0], [20.0, 5.0, 5.0]];
    let tension = 0.0;
    linked(&mut study, at, LinkLaw::Line { stiffness, tension });
    let out = follow(&study);
    balanced(&out, 0.01);
    let most = out.links[0];
    assert_eq!(most.left, 1.0);
    near(most.along, speed * (0.5 * MASS * stiffness).sqrt(), 0.02);
    near(most.time, 0.5 * std::f64::consts::PI * swing, 0.03);
    for h in &out.history {
        near(h.momentum[0], MASS * speed, 1e-6);
        assert!(h.momentum[1].abs() < 1e-6 * MASS * speed);
    }
}

/// Held together in all six ways they turn on as one: after half a turn every
/// corner is on the other side. They turn about the diagonal of y and z: the
/// masses at the nodes of so coarse a mesh follow the diagonals of its cells,
/// so y and z themselves are no principal axes (1.2 degrees beside one), and
/// about them the pair would rightly stagger, by 2 mm at its corners.
#[test]
fn a_rigid_joint_turns_along() {
    let speed = 1e4;
    let mut study = blocks(std::f64::consts::PI / speed);
    let middle = [15.0, 5.0, 5.0];
    let half = std::f64::consts::FRAC_1_SQRT_2;
    let axis = [0.0, half, -half];
    for body in &mut study.bodies {
        body.spin = Some(Spin {
            point: middle,
            speed: axis.map(|a| speed * a),
        });
    }
    let law = LinkLaw::Point {
        axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        stiffness: [f64::INFINITY; 6],
    };
    linked(&mut study, [middle; 2], law);
    let out = follow(&study);
    balanced(&out, 0.01);
    let last = &out.frames[out.frames.len() - 1];
    for (body, fields) in study.bodies.iter().zip(&last.bodies) {
        for (n, x) in body.mesh.nodes.iter().enumerate() {
            // Half a turn keeps what is along the axis and turns the rest round.
            let arm = [0, 1, 2].map(|k| x[k] - middle[k]);
            let along = (0..3).map(|k| arm[k] * axis[k]).sum::<f64>();
            let off = [0, 1, 2].map(|k| {
                let now = arm[k] + fields.displacement[3 * n + k];
                now - (2.0 * along * axis[k] - arm[k])
            });
            let off = off.iter().map(|o| o * o).sum::<f64>().sqrt();
            // The joint opens by some 0.04 mm and slows the turning a little.
            assert!(off < 0.3, "{off} mm from its place");
        }
    }
    // It carries what keeps a block on its circle, m w² r; that comes at
    // once, so it swings up to twice as far.
    let circle = MASS * speed * speed * 10.0;
    let most = out.links[0].along;
    assert!(
        most > 0.95 * circle && most < 2.5 * circle,
        "{most} for {circle}"
    );
}

/// Thrown apart on a bolt that breaks: it lets go of what is left of the
/// speed after its energy, and the force never passes its limit by much.
#[test]
fn a_link_breaks_and_takes_its_energy() {
    let speed = 5000.0;
    let (stiffness, limit, energy) = (5e3, 400.0, 20.0);
    let mut study = blocks(4e-4);
    study.bodies[1].velocity = [speed, 0.0, 0.0];
    let law = LinkLaw::Point {
        axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        stiffness: [stiffness, stiffness, stiffness, 0.0, 0.0, 0.0],
    };
    linked(&mut study, [[15.0, 5.0, 5.0]; 2], law);
    study.links[0].breaks = Some(LinkBreak {
        pull: limit,
        energy,
        ..LinkBreak::NEVER
    });
    let out = follow(&study);
    balanced(&out, 0.02);
    let most = out.links[0];
    assert!(most.broke_at.is_some());
    assert!(
        most.along > limit && most.along < 1.3 * limit,
        "{} N",
        most.along
    );
    let last = out.history.last().unwrap();
    near(last.momentum[0], MASS * speed, 1e-6);
    // Held by its springs at the limit, and torn after it.
    let held = 0.5 * limit * limit / stiffness;
    near(last.energies.broken, energy + held, 0.2);
}

/// Nodes on one line cannot take a moment.
#[test]
fn an_end_on_a_line_is_refused() {
    let mut study = blocks(1e-5);
    let line = LinkLaw::Line {
        stiffness: 1.0,
        tension: 0.0,
    };
    linked(&mut study, [[10.0, 5.0, 5.0], [20.0, 5.0, 5.0]], line);
    study.links[0].from.nodes.truncate(2);
    let mut watch = kangal_impact::Watch {
        progress: &mut |_| true,
        stopped: &|| false,
    };
    let why = kangal_impact::run(&study, &mut watch)
        .unwrap_err()
        .to_string();
    assert!(why.contains("three nodes"), "{why}");
}

/// A tightened bolt pulls with its tension at the start, wherever its ends
/// are then; as they come together it slackens like a spring, and each block
/// has the speed `T / (w m)` when it is slack.
#[test]
fn a_tightened_bolt_pulls_from_the_start() {
    let (stiffness, tension) = (1000.0, 500.0);
    let turning = (2.0 * stiffness / MASS).sqrt();
    let mut study = blocks(0.5 * std::f64::consts::PI / turning);
    // Pressed together before.
    let nodes = study.bodies[1].mesh.nodes.len();
    study.bodies[1].displacement = [-0.01, 0.0, 0.0].repeat(nodes);
    let axes = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let law = LinkLaw::Point {
        axes,
        stiffness: [stiffness, 0.0, 0.0, 0.0, 0.0, 0.0],
    };
    linked(&mut study, [[15.0, 5.0, 5.0]; 2], law);
    study.links[0].tension = Some(tension);
    let out = follow(&study);
    let most = out.links[0];
    assert_eq!(most.left, 1.0);
    near(most.along, tension, 0.01);
    let last = &out.history[out.history.len() - 1];
    near(last.speed[0][0], tension / (turning * MASS), 0.03);
    near(last.speed[1][0], -tension / (turning * MASS), 0.03);
    balanced(&out, 0.01);
}
