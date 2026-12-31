// SPDX-License-Identifier: AGPL-3.0-or-later
//! The blocks of body features (docs/design/artisan-core.md §18), each run
//! in a small graph and checked by the volume of what it makes.

use crate::artisan::registry;
use crate::artisan_geometry::shape_of;
use kangal_artisan::exec::{Evaluation, Executor, NodeState};
use kangal_artisan::{CancelToken, Graph, Node, NodeId, PortRef, Value, Wire};
use std::f64::consts::PI;

/// A graph written by hand, its blocks numbered from 1.
#[derive(Default)]
pub(crate) struct Blocks(pub(crate) Graph);

impl Blocks {
    pub(crate) fn add(&mut self, ty: &str) -> NodeId {
        let id = NodeId(self.0.nodes.len() as u32 + 1);
        self.0.nodes.push(Node::new(id, ty));
        id
    }

    pub(crate) fn set(&mut self, id: NodeId, port: &str, values: Vec<Value>) {
        let node = self.0.node_mut(id).unwrap();
        node.constants.insert(port.into(), values);
    }

    pub(crate) fn number(&mut self, id: NodeId, port: &str, v: f64) {
        self.set(id, port, vec![Value::Number(v)]);
    }

    pub(crate) fn option(&mut self, id: NodeId, name: &str, v: Value) {
        let node = self.0.node_mut(id).unwrap();
        node.options.insert(name.into(), v);
    }

    pub(crate) fn wire(&mut self, from: (NodeId, &str), to: (NodeId, &str)) {
        self.0.wires.push(Wire {
            from: PortRef::new(from.0, from.1),
            to: PortRef::new(to.0, to.1),
        });
    }

    /// A box of 100 x 60 x 20 on the origin, its top at z = 10.
    pub(crate) fn plate(&mut self) -> NodeId {
        let id = self.add("solid.box@1");
        for (port, v) in [("x", 100.0), ("y", 60.0), ("z", 20.0)] {
            self.number(id, port, v);
        }
        id
    }

    /// The faces of `body` that look up.
    pub(crate) fn top(&mut self, body: NodeId) -> NodeId {
        let id = self.add("body.faces_toward@1");
        self.wire((body, "body"), (id, "body"));
        id
    }

    pub(crate) fn run(&self) -> Evaluation {
        Executor::default().run(&registry(), &self.0, &CancelToken::default())
    }

    pub(crate) fn values(&self, id: NodeId, port: &str) -> Vec<Value> {
        let r = self.run();
        assert_eq!(r.state(id), Some(&NodeState::Ok), "{id:?}");
        let tree = r.output(&PortRef::new(id, port)).unwrap();
        tree.values().cloned().collect()
    }

    pub(crate) fn volume(&self, id: NodeId) -> f64 {
        let v = self.values(id, "body");
        let solid = &shape_of(&v[0]).unwrap().solid;
        assert_eq!(kangal_kernel::check_solid(solid), Ok(()));
        crate::measure::solid_properties(solid).unwrap().volume
    }
}

const PLATE: f64 = 100.0 * 60.0 * 20.0;

fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-6 * b.abs().max(1.0), "{a} is not {b}");
}

fn at(x: f64, y: f64, z: f64) -> Value {
    Value::Point(glam::DVec3::new(x, y, z))
}

#[test]
fn holes_are_drilled_at_every_place() {
    let mut g = Blocks::default();
    let plate = g.plate();
    let hole = g.add("solid.hole@1");
    g.wire((plate, "body"), (hole, "body"));
    g.set(
        hole,
        "places",
        vec![at(-30.0, 0.0, 10.0), at(30.0, 0.0, 10.0)],
    );
    g.number(hole, "depth", 12.0);
    near(g.volume(hole), PLATE - 2.0 * PI * 25.0 * 12.0);
    g.option(hole, "type", Value::Text("counterbored".into()));
    near(g.volume(hole), PLATE - 2.0 * PI * (64.0 * 5.0 + 25.0 * 7.0));
}

#[test]
fn a_plate_is_shelled_thickened_and_drafted_by_its_faces() {
    let mut g = Blocks::default();
    let plate = g.plate();
    let top = g.top(plate);
    assert_eq!(g.values(top, "indices").len(), 1);
    let with_faces = |g: &mut Blocks, ty: &str, port: &str| {
        let id = g.add(ty);
        g.wire((plate, "body"), (id, "body"));
        g.wire((top, "indices"), (id, port));
        id
    };
    let shell = with_faces(&mut g, "solid.shell@1", "faces");
    g.number(shell, "inside", 2.0);
    near(g.volume(shell), PLATE - 96.0 * 56.0 * 18.0);
    let thick = with_faces(&mut g, "solid.thickness@1", "faces");
    g.number(thick, "thickness", 5.0);
    near(g.volume(thick), 100.0 * 60.0 * 25.0);

    let side = g.top(plate);
    g.set(side, "direction", vec![Value::Vector(glam::DVec3::X)]);
    let draft = g.add("solid.draft@1");
    g.wire((plate, "body"), (draft, "body"));
    g.wire((side, "indices"), (draft, "faces"));
    let angle = 0.1f64;
    g.number(draft, "angle", angle);
    // Turned about the middle of the side: as much is added as removed.
    near(g.volume(draft), PLATE);
    let closed = g.add("solid.shell@1");
    g.wire((plate, "body"), (closed, "body"));
    near(g.volume(closed), PLATE - 98.0 * 58.0 * 18.0);
}

#[test]
fn a_pad_and_a_pocket_change_the_body_they_get() {
    let mut g = Blocks::default();
    let plate = g.plate();
    let circle = g.add("curve.circle@1");
    g.number(circle, "radius", 10.0);
    let pad = g.add("solid.pad@1");
    g.wire((circle, "curve"), (pad, "profile"));
    g.number(pad, "length", 30.0);
    near(g.volume(pad), PI * 100.0 * 30.0);
    g.wire((plate, "body"), (pad, "body"));
    // Ten of the thirty are inside the plate.
    near(g.volume(pad), PLATE + PI * 100.0 * 20.0);
    let pocket = g.add("solid.pocket@1");
    g.wire((plate, "body"), (pocket, "body"));
    g.wire((circle, "curve"), (pocket, "profile"));
    g.number(pocket, "depth", 4.0);
    g.number(pocket, "second", 10.0);
    near(g.volume(pocket), PLATE - PI * 100.0 * 14.0);
}

#[test]
fn a_rib_follows_an_arc() {
    let mut g = Blocks::default();
    let circle = g.add("curve.circle@1");
    g.number(circle, "radius", 3.0);
    let line = g.add("curve.line@1");
    g.set(line, "start", vec![at(0.0, 0.0, 0.0)]);
    g.set(line, "end", vec![at(0.0, 0.0, 50.0)]);
    let rib = g.add("solid.rib@1");
    g.wire((circle, "curve"), (rib, "profile"));
    g.wire((line, "curve"), (rib, "path"));
    near(g.volume(rib), PI * 9.0 * 50.0);
}

#[test]
fn patterns_copy_and_measures_measure() {
    let mut g = Blocks::default();
    let plate = g.plate();
    let grid = g.add("pattern.rectangular@1");
    g.wire((plate, "body"), (grid, "geometry"));
    g.number(grid, "first_spacing", 150.0);
    g.set(grid, "second_count", vec![Value::Integer(2)]);
    g.number(grid, "second_spacing", 80.0);
    assert_eq!(g.values(grid, "copies").len(), 6);
    let ring = g.add("pattern.circular@1");
    g.wire((plate, "body"), (ring, "geometry"));
    assert_eq!(g.values(ring, "copies").len(), 6);
    let places = g.add("pattern.points@1");
    g.wire((plate, "body"), (places, "geometry"));
    g.set(places, "to", vec![at(0.0, 0.0, 50.0)]);
    let distance = g.add("measure.distance@1");
    g.wire((plate, "body"), (distance, "a"));
    g.wire((places, "copies"), (distance, "b"));
    near(g.values(distance, "distance")[0].as_number().unwrap(), 30.0);
    let mass = g.add("measure.mass@1");
    g.wire((plate, "body"), (mass, "body"));
    near(
        g.values(mass, "mass")[0].as_number().unwrap(),
        PLATE * 7850e-9,
    );
}

#[test]
fn a_refusal_says_what_is_wrong() {
    let mut g = Blocks::default();
    let plate = g.plate();
    let shell = g.add("solid.shell@1");
    g.wire((plate, "body"), (shell, "body"));
    g.set(shell, "faces", vec![Value::Integer(9)]);
    let r = g.run();
    let Some(NodeState::Error(e)) = r.state(shell) else {
        panic!("{:?}", r.state(shell))
    };
    assert!(e.contains("no face 9"), "{e}");
}

/// An angle in degrees on a port in radians is said, not turned into copies
/// that lie anywhere; typed with its unit it is right.
#[test]
fn more_than_a_whole_turn_is_refused_in_words() {
    let mut g = Blocks::default();
    let plate = g.plate();
    let ring = g.add("pattern.circular@1");
    g.wire((plate, "body"), (ring, "geometry"));
    let line = g.add("curve.line@1");
    g.set(line, "start", vec![at(10.0, 0.0, 0.0)]);
    g.set(line, "end", vec![at(10.0, 0.0, 30.0)]);
    let tube = g.add("surface.revolve@1");
    g.wire((line, "curve"), (tube, "curve"));
    for id in [ring, tube] {
        for more in [360.0, -7.0] {
            g.number(id, "angle", more);
            let r = g.run();
            let Some(NodeState::Error(e)) = r.state(id) else {
                panic!("{:?}", r.state(id))
            };
            assert!(e.contains("whole turn") && e.contains("360 deg"), "{e}");
        }
        // A whole turn as it is typed, in degrees or with few digits.
        for whole in [
            Value::Text("360 deg".into()),
            Value::Text("360\u{b0}".into()),
            Value::Number(6.2832),
        ] {
            g.set(id, "angle", vec![whole]);
            assert_eq!(g.run().state(id), Some(&NodeState::Ok));
        }
    }
    assert_eq!(g.values(ring, "copies").len(), 6);
}

/// Every number that is an angle names its unit, on ports and settings of all
/// blocks, and it reaches the list for scripts.
#[test]
fn every_angle_names_its_unit() {
    let reg = registry();
    let mut angles = 0;
    for d in reg.defs() {
        for p in d.inputs.iter().chain(&d.outputs) {
            let called = p.name.contains("angle") && !p.name.contains("triangle");
            let is_angle = p.ty == kangal_artisan::ValueType::Number
                && (called || p.summary.starts_with("The angle"));
            assert!(!is_angle || p.angle().is_some(), "{}.{}", d.id, p.name);
            angles += usize::from(p.angle().is_some());
        }
    }
    assert!(angles > 25, "{angles}");
    let list = crate::artisan::catalogue_json();
    let nodes = list["nodes"].as_array().unwrap();
    let ring = nodes.iter().find(|n| n["type"] == "pattern.circular@1");
    let ports = ring.unwrap()["inputs"].as_array().unwrap();
    let unit = |name: &str| ports.iter().find(|p| p["name"] == name).unwrap()["unit"].clone();
    assert_eq!(unit("angle"), "rad");
    assert!(unit("count").is_null());
}

#[test]
fn curves_and_surfaces_of_the_wireframe_tools() {
    let mut g = Blocks::default();
    let length = |g: &Blocks, id| {
        let v = g.values(id, "curve");
        crate::artisan_geometry::length(&shape_of(&v[0]).unwrap().solid)
    };
    let helix = g.add("curve.helix@1");
    // Three turns of radius 10, 10 up in each.
    let turn = (2.0 * PI * 10.0f64).hypot(10.0);
    let found = length(&g, helix);
    assert!((found - 3.0 * turn).abs() < 1e-3, "{found}");
    let spiral = g.add("curve.spiral@1");
    assert!(length(&g, spiral) > 300.0);
    let polygon = g.add("curve.polygon@1");
    near(length(&g, polygon), 60.0);

    let ellipse = g.add("curve.ellipse@1");
    let pad = g.add("solid.pad@1");
    g.wire((ellipse, "curve"), (pad, "profile"));
    near(g.volume(pad), PI * 200.0 * 20.0);

    let line = g.add("curve.line@1");
    g.set(line, "start", vec![at(10.0, 0.0, 0.0)]);
    g.set(line, "end", vec![at(10.0, 0.0, 30.0)]);
    let tube = g.add("surface.revolve@1");
    g.wire((line, "curve"), (tube, "curve"));
    let wall = g.add("surface.thicken@1");
    g.wire((tube, "surface"), (wall, "surface"));
    let v = g.volume(wall);
    let ring = |r: f64, q: f64| PI * (r * r - q * q).abs() * 30.0;
    let either = [ring(12.0, 10.0), ring(10.0, 8.0)];
    assert!(either.iter().any(|w| (v - w).abs() < 1e-3), "{v}");
    let rim = g.add("curve.boundary@1");
    g.wire((tube, "surface"), (rim, "surface"));
    near(length(&g, rim), 2.0 * 2.0 * PI * 10.0);

    let fill = g.add("surface.fill@1");
    g.wire((polygon, "curve"), (fill, "boundary"));
    let measure = g.add("geometry.measure@1");
    g.wire((fill, "surface"), (measure, "geometry"));
    let area = g.values(measure, "area")[0].as_number().unwrap();
    near(area, 1.5 * 3f64.sqrt() * 100.0);
    let ball = g.add("solid.sphere@1");
    near(g.volume(ball), 4.0 / 3.0 * PI * 1000.0);
}

fn plane_at(origin: glam::DVec3, x: glam::DVec3, y: glam::DVec3) -> Value {
    Value::Plane(kangal_artisan::Plane { origin, x, y })
}

#[test]
fn a_body_is_cut_in_two_and_stretched() {
    use glam::DVec3 as V;
    let mut g = Blocks::default();
    let plate = g.plate();
    // Cut at x = 20 by a plane looking along +X: 30 long in front.
    let cut = g.add("geometry.split@1");
    g.wire((plate, "body"), (cut, "geometry"));
    let plane = plane_at(V::X * 20.0, V::Y, V::Z);
    g.set(cut, "plane", vec![plane.clone()]);
    let volume = |g: &Blocks, port: &str| {
        let v = g.values(cut, port);
        let solid = &shape_of(&v[0]).unwrap().solid;
        crate::measure::solid_properties(solid).unwrap().volume
    };
    near(volume(&g, "front"), 30.0 * 60.0 * 20.0);
    near(volume(&g, "back"), 70.0 * 60.0 * 20.0);

    let section = g.add("geometry.section@1");
    g.wire((plate, "body"), (section, "geometry"));
    g.set(section, "plane", vec![plane]);
    let v = g.values(section, "curve");
    let edge = crate::artisan_geometry::length(&shape_of(&v[0]).unwrap().solid);
    near(edge, 2.0 * (60.0 + 20.0));

    let stretch = g.add("transform.stretch@1");
    g.wire((plate, "body"), (stretch, "geometry"));
    g.number(stretch, "x", 2.0);
    g.number(stretch, "z", 0.5);
    let v = g.values(stretch, "geometry");
    let solid = &shape_of(&v[0]).unwrap().solid;
    let p = crate::measure::solid_properties(solid).unwrap();
    near(p.volume, 100.0 * 60.0 * 20.0);

    // Laid from the xy plane onto the cutting plane: its normal along +X.
    let orient = g.add("transform.orient@1");
    g.wire((plate, "body"), (orient, "geometry"));
    let to = plane_at(V::X * 20.0, V::Y, V::Z);
    g.set(orient, "to", vec![to]);
    let top = g.add("geometry.extremum@1");
    g.wire((orient, "geometry"), (top, "geometry"));
    for (port, d) in [("direction", V::X), ("second", V::Y), ("third", V::Z)] {
        g.set(top, port, vec![Value::Vector(d)]);
    }
    let Value::Point(p) = g.values(top, "point")[0] else {
        panic!("no point");
    };
    assert!((p - V::new(30.0, 50.0, 30.0)).length() < 1e-6, "{p}");
}

#[test]
fn a_boss_is_removed_and_curves_are_cut_and_extended() {
    let mut g = Blocks::default();
    let plate = g.plate();
    let circle = g.add("curve.circle@1");
    g.number(circle, "radius", 8.0);
    let boss = g.add("solid.pad@1");
    g.wire((circle, "curve"), (boss, "profile"));
    g.wire((plate, "body"), (boss, "body"));
    let whole = g.volume(boss);
    near(whole, 120_000.0 + PI * 64.0 * 10.0);
    // Its wall and its end, found by where they are.
    let v = g.values(boss, "body");
    let solid = &shape_of(&v[0]).unwrap().solid;
    let above = |f: &usize| {
        let p = kangal_kernel::measure::face_properties(solid, *f).unwrap();
        p.centroid.z > 10.0 + 1e-6
    };
    let faces: Vec<Value> = (0..solid.faces.len())
        .filter(above)
        .map(|f| Value::Integer(f as i64))
        .collect();
    let clean = g.add("solid.remove_faces@1");
    g.wire((boss, "body"), (clean, "body"));
    g.set(clean, "faces", faces);
    near(g.volume(clean), 120_000.0);

    let line = g.add("curve.line@1");
    g.set(line, "start", vec![at(0.0, 0.0, 0.0)]);
    g.set(line, "end", vec![at(30.0, 0.0, 0.0)]);
    let length = |g: &Blocks, id, port: &str| {
        let v = g.values(id, port);
        crate::artisan_geometry::length(&shape_of(&v[0]).unwrap().solid)
    };
    let cut = g.add("curve.split_at@1");
    g.wire((line, "curve"), (cut, "curve"));
    g.set(cut, "points", vec![at(10.0, 0.0, 0.0)]);
    near(length(&g, cut, "start"), 10.0);
    near(length(&g, cut, "end"), 20.0);
    let longer = g.add("geometry.extrapolate@1");
    g.wire((line, "curve"), (longer, "geometry"));
    g.number(longer, "length", 5.0);
    near(length(&g, longer, "geometry"), 35.0);
    let both = g.add("geometry.join@1");
    g.wire((cut, "start"), (both, "parts"));
    g.wire((cut, "end"), (both, "parts"));
    near(length(&g, both, "geometry"), 30.0);
}
