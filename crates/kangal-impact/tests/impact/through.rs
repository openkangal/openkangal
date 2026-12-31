// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bodies that go through themselves or each other are found afterwards.

use crate::parts::{bar, elastic, follow, DENSITY};
use kangal_field::{ElementBlock, Mesh};
use kangal_impact::{Body, Doubt, Hold, Outcome, Settings, Study, Trust};
use kangal_response::Curve;

/// mm/s, and s: the second block goes 4 mm.
const SPEED: f64 = 20_000.0;
const TIME: f64 = 2e-4;
const GAP: f64 = 1.0;

/// A block 4 mm thick.
fn still() -> Mesh {
    bar(0.0, 10.0, 4.0, 10, 4)
}

/// One 2 mm thick that begins at `from`, in the middle of the first.
fn smaller(from: f64) -> Mesh {
    let mut out = bar(from, 6.0, 2.0, 6, 2);
    out.map_nodes(|[x, y, z]| [x, y + 1.0, z + 1.0]);
    out
}

/// Both in one mesh, joined nowhere: two flaps of one body.
fn together(one: &Mesh, two: &Mesh) -> Mesh {
    let first = one.nodes.len() as u32;
    let mut conn = one.blocks[0].conn.clone();
    conn.extend(two.blocks[0].conn.iter().map(|n| n + first));
    Mesh {
        nodes: [&one.nodes[..], &two.nodes[..]].concat(),
        blocks: vec![ElementBlock {
            ty: one.blocks[0].ty,
            conn,
        }],
        ..Mesh::default()
    }
}

/// Leads all nodes of a body behind the gap against x.
fn led(study: &mut Study, body: usize) {
    study.curves.push(Curve::constant(-SPEED));
    let nodes = study.bodies[body].mesh.nodes.iter().enumerate();
    let far = nodes.filter(|n| n.1[0] > 10.0 + 0.5 * GAP);
    study.holds.extend(far.map(|(node, _)| Hold {
        body,
        node: node as u32,
        direction: [1.0, 0.0, 0.0],
        speed: Some(0),
    }));
}

fn doubted(out: &Outcome) -> Vec<Doubt> {
    let is = |d: &Doubt| matches!(d, Doubt::Through(_));
    out.verdict().doubts.into_iter().filter(is).collect()
}

#[test]
fn a_body_that_goes_through_itself_is_told() {
    let linear = together(&still(), &smaller(10.0 + GAP));
    for mesh in [linear.to_tet10(), linear] {
        let body = Body::new("sheet", mesh, elastic(0.3), DENSITY);
        let mut study = Study::new(vec![body], Settings::until(TIME));
        led(&mut study, 0);
        let out = follow(&study);
        let [found] = out.through[..] else {
            panic!("{:?}", out.through);
        };
        assert_eq!(found.bodies, [0, 0]);
        // Not before the gap is closed.
        assert!(found.time > GAP / SPEED && found.time < TIME, "{found:?}");
        assert_eq!(doubted(&out), [Doubt::Through(false)]);
        assert_eq!(out.verdict().trust, Trust::Poor);
    }
}

/// The same two flaps of one body, the end of the second one led against the
/// first: told to touch itself, it pushes the first one away and nothing goes
/// through.
#[test]
fn a_body_that_touches_itself_does_not_go_through() {
    let linear = together(&still(), &smaller(10.0 + GAP));
    for mesh in [linear.to_tet10(), linear] {
        let body = Body::new("sheet", mesh, elastic(0.3), DENSITY);
        let mut study = Study::new(vec![body], Settings::until(2.0 * TIME));
        study.itself = true;
        study.curves.push(Curve::constant(-0.25 * SPEED));
        let nodes = study.bodies[0].mesh.nodes.iter().enumerate();
        let end = nodes.filter(|n| n.1[0] > 16.0 + GAP - 1e-6);
        study.holds.extend(end.map(|(node, _)| Hold {
            body: 0,
            node: node as u32,
            direction: [1.0, 0.0, 0.0],
            speed: Some(0),
        }));
        assert!(!study.holds.is_empty());
        let out = follow(&study);
        assert!(out.depth > 0.0, "they meet");
        assert_eq!(out.through, []);
    }
}

/// Two bodies push each other; two that are said not to touch go through.
#[test]
fn bodies_that_touch_do_not_go_through() {
    let steel = |name, mesh| Body::new(name, mesh, elastic(0.3), DENSITY);
    let bodies = vec![steel("one", still()), steel("two", smaller(10.0 + GAP))];
    let mut study = Study::new(bodies, Settings::until(TIME));
    study.bodies[1].velocity = [-0.25 * SPEED, 0.0, 0.0];
    study.settings.end = kangal_impact::End::Time(2.0 * TIME);
    let out = follow(&study);
    assert!(out.depth > 0.0, "they meet");
    assert_eq!(out.through, []);
    study.settings.end = kangal_impact::End::Time(TIME);
    study.apart.push([0, 1]);
    led(&mut study, 1);
    let out = follow(&study);
    assert_eq!(out.through.len(), 1, "{:?}", out.through);
    assert_ne!(out.through[0].bodies[0], out.through[0].bodies[1]);
    assert_eq!(doubted(&out), [Doubt::Through(true)]);
}

/// What was drawn in each other did not go there.
#[test]
fn bodies_drawn_in_each_other_are_not_told() {
    let steel = |name, mesh| Body::new(name, mesh, elastic(0.3), DENSITY);
    let bodies = vec![steel("one", still()), steel("two", smaller(5.0))];
    let mut study = Study::new(bodies, Settings::until(1e-6));
    study.apart.push([0, 1]);
    let out = follow(&study);
    assert_eq!(out.through, []);
    assert_eq!(out.verdict().trust, Trust::Good);
}
