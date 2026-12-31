// SPDX-License-Identifier: AGPL-3.0-or-later
//! A flange as a graph without a window: outline, bore and bolt holes, the
//! holes at the points of a divided circle, cut in one extrusion.

use super::registry;
use crate::artisan_geometry::shape_of;
use glam::DVec3;
use kangal_artisan::{CancelToken, Executor, Graph, NodeId, NodeState, Plane, PortRef, Value};
use std::f64::consts::PI;

struct Draft(Graph);

impl Draft {
    fn node(&mut self, ty: &str) -> NodeId {
        self.0.add_node(registry(), ty).unwrap()
    }

    fn set(&mut self, node: NodeId, port: &str, v: Value) {
        let made = self.0.set_constant(registry(), node, port, vec![v]);
        made.unwrap();
    }

    fn wire(&mut self, from: (NodeId, &str), to: (NodeId, &str)) {
        let [from, to] = [from, to].map(|(node, port)| PortRef::new(node, port));
        self.0.connect(registry(), from, to).unwrap();
    }

    fn circle(&mut self, at: DVec3, diameter: f64) -> NodeId {
        let c = self.node("curve.circle@1");
        let plane = Plane::xy(at);
        self.set(c, "plane", Value::Plane(plane));
        self.set(c, "radius", Value::Number(0.5 * diameter));
        c
    }
}

/// The volume of the flange about `at` with `count` bolt holes.
fn volume(at: DVec3, count: i64) -> f64 {
    let mut d = Draft(Graph::default());
    let outline = d.circle(at, 160.0);
    let bore = d.circle(at, 60.0);
    let pitch = d.circle(at, 120.0);
    let divide = d.node("curve.divide@1");
    d.wire((pitch, "curve"), (divide, "curve"));
    d.set(divide, "count", Value::Integer(count));
    let planes = d.node("vector.plane@1");
    d.wire((divide, "points"), (planes, "origin"));
    let holes = d.node("curve.circle@1");
    d.wire((planes, "plane"), (holes, "plane"));
    d.set(holes, "radius", Value::Number(6.5));
    let body = d.node("solid.extrude@1");
    for curve in [outline, bore, holes] {
        d.wire((curve, "curve"), (body, "profile"));
    }
    d.set(body, "height", Value::Number(18.0));

    let ran = Executor::default().run(registry(), &d.0, &CancelToken::new());
    for (id, node) in &ran.nodes {
        assert_eq!(node.state, NodeState::Ok, "{at} {count}: node {id}");
    }
    let made = ran.output(&PortRef::new(body, "body")).unwrap();
    let bodies: Vec<&Value> = made.values().collect();
    assert_eq!(bodies.len(), 1);
    let solid = &shape_of(bodies[0]).unwrap().solid;
    assert_eq!(kangal_kernel::check_solid(solid), Ok(()));
    crate::measure::solid_properties(solid).unwrap().volume
}

/// The first hole, and with an even count the one across, lies level with the
/// middle of the outline.
#[test]
fn a_flange_graph_has_the_volume_of_its_dimensions() {
    let area = |d: f64| PI * d * d / 4.0;
    for at in [DVec3::ZERO, DVec3::new(31.7, -4.3, 7.0)] {
        for count in [3, 4, 8, 11] {
            let want = (area(160.0) - area(60.0) - count as f64 * area(13.0)) * 18.0;
            let found = volume(at, count);
            assert!((found - want).abs() < 1e-6 * want, "{at} {count}: {found}");
        }
    }
}
