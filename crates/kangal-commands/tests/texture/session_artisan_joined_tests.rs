// SPDX-License-Identifier: AGPL-3.0-or-later
//! Closed curves joined of a spline and a line as profiles, and what a graph
//! gives beside the geometry the part takes (docs/design/artisan-core.md §12).

use crate::artisan::{ArtisanEdit, OUTPUT};
use crate::doc::FeatureId;
use crate::session::Session;
use glam::DVec3;
use kangal_artisan::{NodeId, NodeState, PortRef, Value};

struct Graph {
    s: Session,
    id: FeatureId,
}

impl Graph {
    fn new() -> Graph {
        let mut s = Session::new();
        assert!(s.run("artisan_create"));
        let ids = s.cx.doc.state.features.iter().map(|f| f.id);
        let id = ids.max().unwrap();
        Graph { s, id }
    }

    fn edit(&mut self, e: ArtisanEdit) -> Option<u32> {
        let done = self.s.artisan_edit(self.id, &e);
        done.unwrap_or_else(|err| panic!("{e:?}: {err}"))
    }

    fn add(&mut self, ty: &str) -> NodeId {
        let ty = ty.into();
        NodeId(self.edit(ArtisanEdit::AddNode { ty, at: None }).unwrap())
    }

    fn set(&mut self, node: NodeId, port: &str, values: Vec<Value>) {
        let port = port.into();
        self.edit(ArtisanEdit::SetConstant { node, port, values });
    }

    fn wire(&mut self, from: (NodeId, &str), to: (NodeId, &str)) {
        let [from, to] = [from, to].map(|(n, p)| PortRef::new(n, p));
        self.edit(ArtisanEdit::Connect { from, to });
    }

    fn state(&self, node: NodeId) -> NodeState {
        let r = self.s.artisan_results(self.id).unwrap();
        r.states.iter().find(|s| s.0 == node).unwrap().1.clone()
    }

    /// A section at `x`: a spline through five points, closed by a line.
    fn section(&mut self, x: f64) -> NodeId {
        let at = [
            (0.0, 0.0),
            (20.0, 40.0),
            (10.0, 100.0),
            (-10.0, 40.0),
            (-2.0, 0.0),
        ];
        let points = at.map(|(y, z)| Value::Point(DVec3::new(x, y, z)));
        let spline = self.add("curve.spline@1");
        self.set(spline, "points", points.to_vec());
        let line = self.add("curve.line@1");
        self.set(line, "start", vec![points[4].clone()]);
        self.set(line, "end", vec![points[0].clone()]);
        let join = self.add("curve.join@1");
        self.wire((spline, "curve"), (join, "curves"));
        self.wire((line, "curve"), (join, "curves"));
        join
    }

    fn volume(&self) -> f64 {
        let build = &self.s.cx.build;
        assert!(build.errors.is_empty(), "{:?}", build.errors);
        let body = build.body(self.id).expect("a body");
        assert_eq!(kangal_kernel::check_solid(&body.solid), Ok(()));
        crate::measure::solid_properties(&body.solid)
            .unwrap()
            .volume
    }
}

#[test]
fn a_joined_spline_and_line_are_lofted_and_extruded() {
    let mut g = Graph::new();
    let sections = [g.section(0.0), g.section(50.0)];
    let loft = g.add("solid.loft@1");
    g.wire((sections[0], "curve"), (loft, "sections"));
    g.wire((sections[1], "curve"), (loft, "sections"));
    let out = g.add(OUTPUT);
    g.wire((loft, "body"), (out, "geometry"));
    let lofted = g.volume();

    let mut g = Graph::new();
    let section = g.section(0.0);
    let extrude = g.add("solid.extrude@1");
    g.set(extrude, "height", vec![Value::Number(50.0)]);
    g.wire((section, "curve"), (extrude, "profile"));
    let out = g.add(OUTPUT);
    g.wire((extrude, "body"), (out, "geometry"));
    let extruded = g.volume();
    assert!(extruded > 50_000.0, "{extruded}");
    assert!((lofted / extruded - 1.0).abs() < 1e-3, "{lofted}");
}

#[test]
fn what_the_part_does_not_take_is_told() {
    let mut g = Graph::new();
    let solid = g.add("solid.box@1");
    for port in ["x", "y", "z"] {
        g.set(solid, port, vec![Value::Number(10.0)]);
    }
    let out = g.add(OUTPUT);
    g.wire((solid, "body"), (out, "geometry"));
    assert_eq!(g.state(out), NodeState::Ok);
    let line = g.add("curve.line@1");
    let end = Value::Point(DVec3::new(0.0, 0.0, 50.0));
    g.set(line, "end", vec![end]);
    let second = g.add(OUTPUT);
    g.wire((line, "curve"), (second, "geometry"));
    let NodeState::Warning(told) = g.state(second) else {
        panic!("{:?}", g.state(second));
    };
    assert!(told[0].starts_with("1 curves left out"), "{told:?}");
    assert_eq!(g.state(out), NodeState::Ok);
}
