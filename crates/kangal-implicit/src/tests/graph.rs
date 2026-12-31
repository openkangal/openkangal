// SPDX-License-Identifier: AGPL-3.0-or-later
//! The distance-kind table, warnings, refused values and the JSON form.

use super::eval::zoo;
use super::Rng;
use crate::{BuildError, DistanceKind, DistanceLeaf, Graph, JsonError, Tape, TpmsKind};
use glam::DVec3;
use std::sync::Arc;

use DistanceKind::{Bound, Exact, Field};

#[test]
fn distance_kinds_propagate_by_the_table() {
    let mut g = Graph::new();
    let s = g.sphere(1.0).unwrap();
    let b = g.cuboid(DVec3::ONE).unwrap();
    let gy = g.gyroid(4.0, 0.5).unwrap();
    let k = |g: &Graph, n| g.kind(n).unwrap();
    // Primitives are exact, TPMS fields.
    for n in [
        s,
        b,
        g.rounded_box(DVec3::ONE, 0.2).unwrap(),
        g.cylinder(1.0, 2.0).unwrap(),
        g.cone(1.0, 0.0, 2.0).unwrap(),
        g.torus(2.0, 0.5).unwrap(),
        g.half_space(DVec3::Z, 0.0).unwrap(),
    ] {
        assert_eq!(k(&g, n), Exact);
    }
    assert_eq!(k(&g, gy), Field);
    // Rigid motions and uniform scales keep the kind; a stretch makes a
    // bound.
    let t = g.translate(s, DVec3::X).unwrap();
    let r = g.rotate(s, DVec3::Y, 1.0).unwrap();
    let us = g.scale(s, DVec3::splat(2.0)).unwrap();
    let ns = g.scale(s, DVec3::new(1.0, 2.0, 1.0)).unwrap();
    let ngy = g.scale(gy, DVec3::new(1.0, 2.0, 1.0)).unwrap();
    assert_eq!(
        [t, r, us, ns, ngy].map(|n| k(&g, n)),
        [Exact, Exact, Exact, Bound, Field]
    );
    // Min and max of distances are bounds; with a field, a field.
    let u = g.union(s, b).unwrap();
    let i = g.intersection(s, b).unwrap();
    let d = g.difference(s, b).unwrap();
    let uf = g.union(s, gy).unwrap();
    let ub = g.union(u, i).unwrap();
    assert_eq!(
        [u, i, d, uf, ub].map(|n| k(&g, n)),
        [Bound, Bound, Bound, Field, Bound]
    );
    // Smooth blends are fields.
    let su = g.smooth_union(s, b, 0.3).unwrap();
    let sd = g.smooth_difference(s, b, 0.3).unwrap();
    assert_eq!([su, sd].map(|n| k(&g, n)), [Field, Field]);
    // Offset, shell and clamp keep a bound, never exact.
    let o = g.offset(s, 0.5).unwrap();
    let sh = g.shell(u, 0.2).unwrap();
    let cl = g.clamp(s, -1.0, 1.0).unwrap();
    assert_eq!([o, sh, cl].map(|n| k(&g, n)), [Bound, Bound, Bound]);
    // A remap that does not stretch keeps a bound.
    let shrink = g.remap(s, [0.0, 2.0], [0.0, 1.0]).unwrap();
    let flip = g.remap(s, [0.0, 1.0], [0.0, -1.0]).unwrap();
    let stretch = g.remap(s, [0.0, 1.0], [0.0, 3.0]).unwrap();
    assert_eq!(
        [shrink, flip, stretch].map(|n| k(&g, n)),
        [Bound, Bound, Field]
    );
    assert!(g.warnings().is_empty());
    // Offset and shell of a field build, with a warning naming the node.
    let og = g.offset(gy, 0.2).unwrap();
    let shg = g.shell(su, 0.2).unwrap();
    assert_eq!([og, shg].map(|n| k(&g, n)), [Field, Field]);
    let warned: Vec<_> = g.warnings().iter().map(|w| w.node).collect();
    assert_eq!(warned, vec![og, shg]);
    // Building the same node again does not warn twice.
    g.offset(gy, 0.2).unwrap();
    assert_eq!(g.warnings().len(), 2);
}

#[test]
fn bad_values_are_refused_by_name() {
    let mut g = Graph::new();
    let s = g.sphere(1.0).unwrap();
    assert_eq!(g.sphere(0.0), Err(BuildError::BadValue("sphere radius")));
    assert_eq!(
        g.sphere(f64::NAN),
        Err(BuildError::BadValue("sphere radius"))
    );
    assert!(g.cuboid(DVec3::new(1.0, -1.0, 1.0)).is_err());
    assert!(g.rounded_box(DVec3::ONE, 2.0).is_err());
    assert!(g.cone(0.0, 0.0, 1.0).is_err());
    assert!(g.torus(1.0, 2.0).is_err());
    assert!(g.half_space(DVec3::ZERO, 1.0).is_err());
    assert!(g.shell(s, 0.0).is_err());
    assert!(g.scale(s, DVec3::new(1.0, 0.0, 1.0)).is_err());
    assert!(g.rotate(s, DVec3::ZERO, 1.0).is_err());
    assert!(g.tpms(TpmsKind::Gyroid, 2.0, 3.0).is_err());
    assert!(g.remap(s, [1.0, 1.0], [0.0, 1.0]).is_err());
    assert!(g.clamp(s, 1.0, 1.0).is_err());
    let foreign = crate::NodeId(999);
    assert_eq!(g.union(s, foreign), Err(BuildError::UnknownNode(foreign)));
    assert!(Tape::new(&g, foreign).is_err());
    assert!(g.union_all(&[]).is_err());
}

/// A leaf for the JSON tests: a sphere of radius 2 by another route.
#[derive(Debug)]
struct Ball;

impl DistanceLeaf for Ball {
    fn name(&self) -> &str {
        "ball"
    }
    fn kind(&self) -> DistanceKind {
        Exact
    }
    fn eval(&self, p: DVec3) -> f64 {
        p.length() - 2.0
    }
}

#[test]
fn json_round_trips_bit_for_bit() {
    let mut g = Graph::new();
    let mut nodes = zoo(&mut g);
    let ball: Arc<dyn DistanceLeaf> = Arc::new(Ball);
    let leaf = g.leaf(ball.clone());
    assert_eq!(g.leaf(ball.clone()), leaf, "the same leaf is one node");
    let moved = g.translate(leaf, DVec3::new(0.5, 0.0, 0.0)).unwrap();
    let all: Vec<_> = nodes.iter().map(|n| n.1).collect();
    let everything = g.union_all(&all).unwrap();
    let with_leaf = g.difference(everything, moved).unwrap();
    nodes.push(("everything with a leaf", with_leaf));
    let resolve = |name: &str| (name == "ball").then(|| ball.clone());
    let mut r = Rng::new(31);
    for (name, n) in nodes {
        let text = g.to_json(n).unwrap();
        let (h, root) = Graph::from_json(&text, &resolve).unwrap();
        assert_eq!(
            h.to_json(root).unwrap(),
            text,
            "{name}: writes back the same"
        );
        assert_eq!(h.kind(root), g.kind(n), "{name}");
        let (a, b) = (Tape::new(&g, n).unwrap(), Tape::new(&h, root).unwrap());
        assert_eq!(a.instrs(), b.instrs(), "{name}: same tape");
        for _ in 0..50 {
            let p = r.point(DVec3::splat(-6.0), DVec3::splat(6.0));
            assert_eq!(a.eval(p).to_bits(), b.eval(p).to_bits(), "{name}");
        }
    }
}

#[test]
fn json_errors_name_what_is_wrong() {
    let none = |_: &str| -> Option<Arc<dyn DistanceLeaf>> { None };
    let doc = |nodes: &str, root: u64| {
        format!(r#"{{"format":"kangal-implicit","version":1,"root":{root},"nodes":[{nodes}]}}"#)
    };
    let err = |text: String| Graph::from_json(&text, &none).unwrap_err();
    assert_eq!(
        err(doc(
            r#"{"op":"sphere@1","radius":1},{"op":"twist@1","a":0}"#,
            1
        )),
        JsonError::UnknownOp("twist@1".into())
    );
    assert_eq!(
        err(doc(r#"{"op":"sphere@2","radius":1}"#, 0)),
        JsonError::UnknownOp("sphere@2".into())
    );
    assert_eq!(
        err(doc(r#"{"op":"leaf@1","name":"housing"}"#, 0)),
        JsonError::UnknownLeaf("housing".into())
    );
    assert_eq!(
        err(doc(r#"{"op":"union@1","a":0,"b":0}"#, 0)),
        JsonError::BadReference { node: 0, to: 0 }
    );
    assert_eq!(
        err(doc(r#"{"op":"sphere@1","radius":-1}"#, 0)),
        JsonError::Build {
            node: 0,
            error: BuildError::BadValue("sphere radius")
        }
    );
    assert!(matches!(
        err(doc(r#"{"op":"sphere@1"}"#, 0)),
        JsonError::Format(s) if s.contains("radius")
    ));
    assert!(matches!(err("{".into()), JsonError::Syntax(_)));
    assert_eq!(
        err(r#"{"format":"kangal-implicit","version":7,"root":0,"nodes":[]}"#.into()),
        JsonError::Version(7)
    );
    // A document written by hand reads.
    let (g, root) = Graph::from_json(
        &doc(
            r#"{"op":"sphere@1","radius":5.0},{"op":"box@1","half":[4,4,4]},{"op":"union@1","a":0,"b":1}"#,
            2,
        ),
        &none,
    )
    .unwrap();
    assert_eq!(Tape::new(&g, root).unwrap().eval(DVec3::ZERO), -5.0);
}
