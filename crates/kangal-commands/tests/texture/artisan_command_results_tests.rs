// SPDX-License-Identifier: AGPL-3.0-or-later
//! Blocks beside their commands (docs/design/artisan-core.md §18): the same
//! inputs go to the command in a part and to the block in a graph, and the
//! results must measure the same.

use crate::artisan::registry;
use crate::artisan_geometry::{shape_of, Shape};
use crate::cutting::Trim;
use crate::doc::{Extrusion, FeatureId, FeatureKind, Hole, Limit, LimitType, Reference};
use crate::doc::{Rib, Stiffener, ThreadStandard};
use crate::gsd_curve::GsdParallel;
use crate::gsd_surface::{GsdMultiSections, GsdSection, GsdSweep, SweepType};
use crate::gsd_wire::{IsoCurve, Spine};
use crate::law::{ConnectCurve, ConnectEnd};
use crate::naming::SubName;
use crate::reference::{PlaneDef, PointDef};
use crate::session::Session;
use crate::sew_surface::SewSurface;
use crate::shaping::Network;
use crate::sketch::{Sketch, SketchEntity, Support};
use crate::surface_ops::{BlendEnd, GsdBlend, GsdOffset};
use crate::wireframe::Polyline;
use glam::{DVec2, DVec3};
use kangal_artisan::exec::{Executor, NodeState};
use kangal_artisan::{CancelToken, Graph, Node, NodeId, Plane, PortRef, Value};
use kangal_kernel::brep::{BodyKind, Solid};

/// A part whose features are made as the dialogs leave them.
struct Part(Session);

impl Part {
    fn new() -> Part {
        Part(Session::new())
    }

    fn add(&mut self, kind: FeatureKind) -> FeatureId {
        let name = kind.base_name();
        self.0.cx.doc.add(name, kind)
    }

    fn point(&mut self, p: [f64; 3]) -> Reference {
        let [x, y, z] = p;
        let def = PointDef::Coordinates {
            x,
            y,
            z,
            reference: None,
        };
        Reference::Plane(self.add(FeatureKind::RefPoint(def)))
    }

    /// The polyline through points, as a curve to refer to.
    fn curve(&mut self, points: &[[f64; 3]]) -> Reference {
        let points = points.iter().map(|p| self.point(*p)).collect();
        let line = Polyline {
            points,
            radius: 0.0,
            closed: false,
            corners: Vec::new(),
        };
        Reference::Plane(self.add(FeatureKind::Polyline(line)))
    }

    fn plane(&mut self, origin: [f64; 3], x: [f64; 3], y: [f64; 3]) -> FeatureId {
        let link = None;
        self.add(FeatureKind::RefPlane(PlaneDef::Explicit {
            origin,
            x,
            y,
            link,
        }))
    }

    fn sketch(&mut self, plane: FeatureId, curves: &[SketchEntity]) -> FeatureId {
        let mut sketch = Sketch::new(Support::Plane(plane));
        for c in curves {
            sketch.add(c.clone());
        }
        self.add(FeatureKind::Sketch(sketch))
    }

    /// A block of material between two corners.
    fn block(&mut self, a: [f64; 3], b: [f64; 3]) -> FeatureId {
        let base = self.plane([0.0, 0.0, a[2]], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        let corner = |x, y| DVec2::new(x, y);
        let c = [
            corner(a[0], a[1]),
            corner(b[0], a[1]),
            corner(b[0], b[1]),
            corner(a[0], b[1]),
        ];
        let side = |k: usize| SketchEntity::Line {
            a: c[k],
            b: c[(k + 1) % 4],
        };
        let sketch = self.sketch(base, &[side(0), side(1), side(2), side(3)]);
        self.add(FeatureKind::Pad(Extrusion::new(sketch, b[2] - a[2])))
    }

    /// The flat strip a line sweeps 40 mm along `up`.
    fn strip(&mut self, line: &[[f64; 3]], up: [f64; 3]) -> Reference {
        let guide = self.curve(line);
        let moved: Vec<[f64; 3]> = line
            .iter()
            .map(|p| [0, 1, 2].map(|k| p[k] + 40.0 * up[k]))
            .collect();
        let other = self.curve(&moved);
        self.between(guide, other)
    }

    fn between(&mut self, a: Reference, b: Reference) -> Reference {
        Reference::Plane(self.add(FeatureKind::Sweep(GsdSweep {
            kind: SweepType::Line,
            guide: Some(a),
            guide2: Some(b),
            ..GsdSweep::default()
        })))
    }

    /// What the feature made, after an update.
    fn made(&mut self, id: FeatureId) -> Solid {
        self.0.rebuild();
        let build = &self.0.cx.build;
        assert_eq!(build.error(id), None, "{id:?}");
        build.shape(id).expect("no result").solid.clone()
    }

    fn made_by(&mut self, r: &Reference) -> Solid {
        match r {
            Reference::Plane(id) => self.made(*id),
            _ => panic!("not a whole feature"),
        }
    }

    /// What a new feature of `kind` makes.
    fn result(&mut self, kind: FeatureKind) -> Solid {
        let id = self.add(kind);
        self.made(id)
    }

    /// The name and index of the face through `p` whose normal is `n`.
    fn face(&mut self, body: FeatureId, p: DVec3, n: DVec3) -> (Support, usize) {
        self.0.rebuild();
        let shape = self.0.cx.build.shape(body).unwrap();
        let found = shape.solid.faces.iter().position(|f| {
            f.plane().is_some_and(|q| {
                q.normal().cross(n).length() < 1e-9 && (q.origin - p).dot(n).abs() < 1e-9
            })
        });
        let k = found.expect("no such face");
        (Support::Face(shape.faces[k]), k)
    }
}

/// One block run on constants.
struct Block(Node);

impl Block {
    fn new(ty: &str) -> Block {
        Block(Node::new(NodeId(1), ty))
    }

    fn values(mut self, port: &str, values: Vec<Value>) -> Block {
        self.0.constants.insert(port.into(), values);
        self
    }

    fn give(self, port: &str, solids: &[&Solid]) -> Block {
        let value = |s: &&Solid| Shape::of_body((*s).clone()).unwrap().into_value();
        self.values(port, solids.iter().map(value).collect())
    }

    fn number(self, port: &str, v: f64) -> Block {
        self.values(port, vec![Value::Number(v)])
    }

    fn option(mut self, name: &str, v: Value) -> Block {
        self.0.options.insert(name.into(), v);
        self
    }

    fn output(self, port: &str) -> Value {
        let mut graph = Graph::default();
        graph.nodes.push(self.0);
        let run = Executor::default().run(&registry(), &graph, &CancelToken::default());
        assert_eq!(run.state(NodeId(1)), Some(&NodeState::Ok));
        let tree = run.output(&PortRef::new(NodeId(1), port)).unwrap();
        let first = tree.values().next().unwrap().clone();
        first
    }

    fn solid(self, port: &str) -> Solid {
        shape_of(&self.output(port)).unwrap().solid.clone()
    }
}

/// How much there is of a body, and where: its length, area or volume and
/// the box around it.
fn measured(s: &Solid) -> (f64, DVec3, DVec3) {
    let size = match s.kind().unwrap() {
        BodyKind::Wire => crate::measure::wire_length(s).0,
        BodyKind::Sheet => crate::measure::sheet_properties(s).unwrap().area,
        _ => crate::measure::solid_properties(s).unwrap().volume,
    };
    let points = || s.vertices.iter().copied();
    let low = points().fold(DVec3::INFINITY, DVec3::min);
    (size, low, points().fold(DVec3::NEG_INFINITY, DVec3::max))
}

fn same(block: &Solid, command: &Solid) {
    assert_eq!(block.kind(), command.kind());
    let ((a, a0, a1), (b, b0, b1)) = (measured(block), measured(command));
    assert!((a - b).abs() < 1e-6 * b, "{a} is not {b}");
    assert!(a0.distance(b0) < 1e-6 && a1.distance(b1) < 1e-6);
}

/// The plane at `origin` whose x axis is the global one.
fn frame(origin: DVec3, y: DVec3) -> Value {
    let x = DVec3::X;
    Value::Plane(Plane { origin, x, y })
}

fn refs(solids: &[Solid]) -> Vec<&Solid> {
    solids.iter().collect()
}

fn yes() -> Value {
    Value::Bool(true)
}

const WAVE: [[f64; 3]; 4] = [
    [0.0, 0.0, 0.0],
    [20.0, 0.0, 6.0],
    [40.0, 0.0, 2.0],
    [60.0, 0.0, 9.0],
];

#[test]
fn a_parallel_on_a_flat_face_keeps_its_corners() {
    let mut part = Part::new();
    let plate = part.block([-20.0, -20.0, 0.0], [80.0, 60.0, 10.0]);
    let (top, index) = part.face(plate, DVec3::Z * 10.0, DVec3::Z);
    let Support::Face(top) = top else {
        panic!("not a face")
    };
    let support = Reference::Sub(SubName::Face(top));
    let body = part.made(plate);
    let curve = part.curve(&[[0.0, 0.0, 10.0], [30.0, 0.0, 10.0], [30.0, 20.0, 10.0]]);
    let line = part.made_by(&curve);
    for reversed in [false, true] {
        let command = part.result(FeatureKind::Parallel(GsdParallel {
            curve: Some(curve.clone()),
            support: Some(support.clone()),
            distance: 4.0,
            reversed,
            ..GsdParallel::default()
        }));
        let block = Block::new("curve.parallel@1")
            .give("curve", &[&line])
            .give("surface", &[&body])
            .values("face", vec![Value::Integer(index as i64)])
            .number("distance", if reversed { -4.0 } else { 4.0 });
        same(&block.solid("curve"), &command);
    }
}

#[test]
fn a_plane_between_two_is_the_commands() {
    let mut part = Part::new();
    let (c, s) = (0.6, 0.8);
    let a = part.plane([0.0, 0.0, 10.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
    let b = part.plane([5.0, 0.0, 40.0], [1.0, 0.0, 0.0], [0.0, c, s]);
    let def = PlaneDef::Between {
        first: Reference::Plane(a),
        second: Reference::Plane(b),
        ratio: 0.25,
    };
    let id = part.add(FeatureKind::RefPlane(def));
    part.0.rebuild();
    let command = crate::reference::plane_feature(&part.0.cx.doc, &part.0.cx.build, id).unwrap();
    let made = Block::new("plane.between@1")
        .values("a", vec![frame(DVec3::Z * 10.0, DVec3::Y)])
        .values(
            "b",
            vec![frame(DVec3::new(5.0, 0.0, 40.0), DVec3::new(0.0, c, s))],
        )
        .number("ratio", 0.25)
        .output("plane");
    let Value::Plane(made) = made else {
        panic!("no plane")
    };
    assert!(made.normal().distance(command.normal()) < 1e-9);
    assert!((made.origin - command.origin).dot(command.normal()).abs() < 1e-9);
}

#[test]
fn surfaces_of_curves_are_the_commands() {
    let mut part = Part::new();
    let moved = |y: f64, up: f64| WAVE.map(|[x, _, z]| [x, y, z * up]);
    let curves: Vec<Reference> = [(0.0, 1.0), (30.0, 0.4), (70.0, 1.5)]
        .map(|(y, up)| part.curve(&moved(y, up)))
        .into();
    let wires: Vec<Solid> = curves.iter().map(|c| part.made_by(c)).collect();
    let line = part.between(curves[0].clone(), curves[1].clone());
    let block = Block::new("surface.between@1")
        .give("a", &[&wires[0]])
        .give("b", &[&wires[1]]);
    same(&block.solid("surface"), &part.made_by(&line));

    let command = part.result(FeatureKind::MultiSectionsSurface(GsdMultiSections {
        sections: curves.iter().cloned().map(GsdSection::new).collect(),
        ..GsdMultiSections::default()
    }));
    let block = Block::new("surface.sections@1").give("sections", &refs(&wires));
    same(&block.solid("surface"), &command);
}

#[test]
fn a_network_is_the_commands() {
    let mut part = Part::new();
    let line = |part: &mut Part, a, b| part.curve(&[a, b]);
    let first = vec![
        line(&mut part, [0.0, 0.0, 0.0], [50.0, 0.0, 10.0]),
        line(&mut part, [0.0, 40.0, 5.0], [50.0, 40.0, 0.0]),
    ];
    let second = vec![
        line(&mut part, [0.0, 0.0, 0.0], [0.0, 40.0, 5.0]),
        line(&mut part, [50.0, 0.0, 10.0], [50.0, 40.0, 0.0]),
    ];
    let wires = |part: &mut Part, of: &[Reference]| -> Vec<Solid> {
        of.iter().map(|c| part.made_by(c)).collect()
    };
    let (a, b) = (wires(&mut part, &first), wires(&mut part, &second));
    let command = part.result(FeatureKind::Network(Network {
        first,
        second,
        ..Network::default()
    }));
    let block = Block::new("surface.network@1")
        .give("first", &refs(&a))
        .give("second", &refs(&b));
    same(&block.solid("surface"), &command);
}

#[test]
fn an_offset_surface_and_its_curves_are_the_commands() {
    let mut part = Part::new();
    let (a, b) = (
        part.curve(&[[0.0, 0.0, 0.0], [50.0, 0.0, 10.0]]),
        part.curve(&[[0.0, 40.0, 8.0], [50.0, 40.0, 0.0]]),
    );
    let twisted = part.between(a, b);
    let sheet = part.made_by(&twisted);
    let command = part.result(FeatureKind::SurfaceOffset(GsdOffset {
        surface: Some(twisted.clone()),
        distance: 3.0,
        ..GsdOffset::default()
    }));
    let block = Block::new("surface.offset@1")
        .give("surface", &[&sheet])
        .number("distance", 3.0);
    same(&block.solid("surface"), &command);

    let at = [20.0, 15.0, 6.0];
    let point = part.point(at);
    for swapped in [false, true] {
        let command = part.result(FeatureKind::IsoCurve(IsoCurve {
            support: Some(twisted.clone()),
            point: Some(point.clone()),
            swapped,
            more: Vec::new(),
        }));
        let block = Block::new("curve.iso@1")
            .give("surface", &[&sheet])
            .values("point", vec![Value::Point(DVec3::from_array(at))])
            .option("other_way", Value::Bool(swapped));
        same(&block.solid("curve"), &command);
    }
}

#[test]
fn a_spine_is_the_commands() {
    let mut part = Part::new();
    let (c, s) = (0.8, 0.6);
    let planes = [
        ([0.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
        ([7.0, 3.0, 30.0], [0.0, c, s]),
        ([-4.0, 5.0, 60.0], [0.0, 1.0, 0.0]),
    ];
    let sections = planes
        .iter()
        .map(|(o, y)| Reference::Plane(part.plane(*o, [1.0, 0.0, 0.0], *y)))
        .collect();
    let command = part.result(FeatureKind::Spine(Spine { sections }));
    let given = planes.map(|(o, y)| frame(o.into(), y.into()));
    let block = Block::new("curve.spine@1").values("planes", given.into());
    same(&block.solid("curve"), &command);
}

#[test]
fn a_surface_is_sewn_as_the_command_does() {
    let mut part = Part::new();
    let plate = part.block([0.0, 0.0, 0.0], [60.0, 40.0, 10.0]);
    let body = part.made(plate);
    // Across the plate, half way up, and past it on every side.
    let mid = part.strip(&[[-10.0, -10.0, 4.0], [80.0, -10.0, 4.0]], [0.0, 1.5, 0.0]);
    let sheet = part.made_by(&mid);
    let command = part.result(FeatureKind::SewSurface(SewSurface {
        surface: Some(mid),
        other_side: true,
    }));
    let block = Block::new("solid.sew@1")
        .give("body", &[&body])
        .give("surface", &[&sheet])
        .option("other_side", yes());
    same(&block.solid("body"), &command);
}

/// A plate, a wall at x = 0 to 20 and a roof over the plate: the space
/// between is 30 high. The last pad, whose body holds all three.
fn bracket(part: &mut Part) -> FeatureId {
    part.block([0.0, 0.0, 0.0], [100.0, 60.0, 10.0]);
    part.block([0.0, 0.0, 0.0], [20.0, 60.0, 50.0]);
    part.block([0.0, 0.0, 40.0], [100.0, 60.0, 50.0])
}

/// A circle in a sketch, whose origin is the part's seen on its plane.
fn circle(x: f64, y: f64, radius: f64) -> SketchEntity {
    let center = DVec2::new(x, y);
    SketchEntity::Circle { center, radius }
}

#[test]
fn a_pad_and_a_pocket_end_at_faces_as_the_commands_do() {
    let up_to = |kind, target| Limit {
        kind,
        target,
        ..Limit::dimension(0.0)
    };
    for (name, kind) in [
        ("face", LimitType::UpToPlane),
        ("next", LimitType::UpToNext),
        ("last", LimitType::UpToLast),
    ] {
        for pocket in [false, true] {
            let mut part = Part::new();
            let roof = bracket(&mut part);
            let body = part.made(roof);
            let z = if pocket { 50.0 } else { 0.0 };
            let (under, index) = part.face(roof, DVec3::Z * 40.0, DVec3::Z);
            let base = part.plane([60.0, 30.0, z], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
            let profile = part.sketch(base, &[circle(60.0, 30.0, 6.0)]);
            let wire = Block::new("curve.circle@1")
                .values("plane", vec![frame(DVec3::new(60.0, 30.0, z), DVec3::Y)])
                .number("radius", 6.0)
                .solid("curve");
            let extrusion = Extrusion {
                first: up_to(kind, (name == "face").then_some(under)),
                ..Extrusion::new(profile, 0.0)
            };
            let (ty, feature) = match pocket {
                true => ("solid.pocket@1", FeatureKind::Pocket(extrusion)),
                false => ("solid.pad@1", FeatureKind::Pad(extrusion)),
            };
            let command = part.result(feature);
            let block = Block::new(ty)
                .give("body", &[&body])
                .give("profile", &[&wire]);
            let block = match name {
                "face" => block.values("up_to", vec![Value::Integer(index as i64)]),
                _ => block.option("end", Value::Text(name.into())),
            };
            same(&block.solid("body"), &command);
        }
    }
}

#[test]
fn a_threaded_hole_up_to_the_last_face_is_the_commands() {
    let mut part = Part::new();
    let roof = bracket(&mut part);
    let body = part.made(roof);
    let top = part.plane([60.0, 30.0, 50.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
    let place = SketchEntity::Point {
        p: DVec2::new(60.0, 30.0),
    };
    let sketch = part.sketch(top, &[place]);
    let mut hole = Hole::new(sketch);
    hole.limit.kind = LimitType::UpToLast;
    hole.thread.threaded = true;
    hole.thread.standard = ThreadStandard::MetricCoarse;
    let rows = crate::thread::table(ThreadStandard::MetricCoarse);
    hole.set_thread_size(rows.iter().position(|r| r.name == "M8").unwrap());
    let command = part.result(FeatureKind::Hole(hole));
    let block = Block::new("solid.hole@1")
        .give("body", &[&body])
        .values("places", vec![Value::Point(DVec3::new(60.0, 30.0, 50.0))])
        .option("end", Value::Text("last".into()))
        .option("thread", Value::Text("m8".into()));
    same(&block.solid("body"), &command);
}

#[test]
fn a_slot_and_a_stiffener_are_the_commands() {
    let mut part = Part::new();
    let roof = bracket(&mut part);
    let body = part.made(roof);
    let path = part.curve(&[[30.0, 30.0, 10.0], [90.0, 30.0, 10.0]]);
    let line = part.made_by(&path);
    let side = part.plane([30.0, 30.0, 10.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]);
    let profile = part.sketch(side, &[circle(30.0, 10.0, 3.0)]);
    let across = Plane {
        origin: DVec3::new(30.0, 30.0, 10.0),
        x: DVec3::Y,
        y: DVec3::Z,
    };
    let round = Block::new("curve.circle@1")
        .values("plane", vec![Value::Plane(across)])
        .number("radius", 3.0)
        .solid("curve");
    let command = part.result(FeatureKind::Slot(Rib {
        center: Some(path),
        ..Rib::new(profile)
    }));
    let block = Block::new("solid.slot@1")
        .give("body", &[&body])
        .give("profile", &[&round])
        .give("path", &[&line]);
    same(&block.solid("body"), &command);

    // The corner between a plate and a wall.
    let mut part = Part::new();
    part.block([0.0, 0.0, 0.0], [100.0, 60.0, 10.0]);
    let wall = part.block([0.0, 0.0, 0.0], [20.0, 60.0, 50.0]);
    let body = part.made(wall);
    let middle = part.plane([0.0, 30.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    let brace = SketchEntity::Line {
        a: DVec2::new(20.0, 30.0),
        b: DVec2::new(45.0, 10.0),
    };
    let sketch = part.sketch(middle, &[brace]);
    let command = part.result(FeatureKind::Stiffener(Stiffener {
        thickness1: 6.0,
        ..Stiffener::new(sketch)
    }));
    let brace = part.curve(&[[20.0, 30.0, 30.0], [45.0, 30.0, 10.0]]);
    let brace = part.made_by(&brace);
    let upright = Plane {
        origin: DVec3::Y * 30.0,
        x: DVec3::X,
        y: DVec3::Z,
    };
    let block = Block::new("solid.stiffener@1")
        .give("body", &[&body])
        .give("profile", &[&brace])
        .values("plane", vec![Value::Plane(upright)])
        .number("thickness", 6.0);
    same(&block.solid("body"), &command);
}

#[test]
fn curves_are_connected_and_trimmed_as_the_commands_do() {
    let mut part = Part::new();
    let a = part.curve(&[[0.0, 0.0, 0.0], [30.0, 0.0, 0.0]]);
    let b = part.curve(&[[50.0, 20.0, 5.0], [90.0, 25.0, 5.0]]);
    let (la, lb) = (part.made_by(&a), part.made_by(&b));
    for trim in [false, true] {
        let end = |curve: &Reference| ConnectEnd {
            curve: Some(curve.clone()),
            ..ConnectEnd::default()
        };
        let command = part.result(FeatureKind::ConnectCurve(ConnectCurve {
            first: end(&a),
            second: end(&b),
            trim,
            base: None,
        }));
        let block = Block::new("curve.connect@1")
            .give("a", &[&la])
            .give("b", &[&lb])
            .option("join", Value::Bool(trim));
        same(&block.solid("curve"), &command);
    }
    let cross = part.curve(&[[10.0, -20.0, 0.0], [10.0, 30.0, 0.0]]);
    let lc = part.made_by(&cross);
    trims_alike(&mut part, (&a, &la), (&cross, &lc));
}

fn trims_alike(part: &mut Part, a: (&Reference, &Solid), b: (&Reference, &Solid)) {
    for (other_first, other_second) in [(false, false), (true, false), (false, true)] {
        let command = part.result(FeatureKind::Trim(Trim {
            first: Some(a.0.clone()),
            second: Some(b.0.clone()),
            other_first,
            other_second,
            ..Trim::new()
        }));
        let block = Block::new("geometry.trim@1")
            .give("a", &[a.1])
            .give("b", &[b.1])
            .option("other_first", Value::Bool(other_first))
            .option("other_second", Value::Bool(other_second));
        same(&block.solid("geometry"), &command);
    }
}

#[test]
fn surfaces_are_trimmed_and_blended_as_the_commands_do() {
    let mut part = Part::new();
    let floor = part.strip(&[[0.0, 0.0, 0.0], [60.0, 0.0, 0.0]], [0.0, 1.0, 0.0]);
    let wall = part.strip(&[[25.0, 0.0, -15.0], [25.0, 40.0, -15.0]], [0.0, 0.0, 1.0]);
    let (f, w) = (part.made_by(&floor), part.made_by(&wall));
    trims_alike(&mut part, (&floor, &f), (&wall, &w));

    let high = part.strip(&[[90.0, 0.0, 30.0], [90.0, 40.0, 30.0]], [1.0, 0.0, 0.0]);
    let low_edge = part.curve(&[[60.0, 0.0, 0.0], [60.0, 40.0, 0.0]]);
    let high_edge = part.curve(&[[90.0, 0.0, 30.0], [90.0, 40.0, 30.0]]);
    let end = |curve: &Reference, support: &Reference| BlendEnd {
        curve: Some(curve.clone()),
        support: Some(support.clone()),
        ..BlendEnd::default()
    };
    let command = part.result(FeatureKind::Blend(GsdBlend {
        first: end(&low_edge, &floor),
        second: end(&high_edge, &high),
    }));
    let solids = [&low_edge, &high_edge, &floor, &high].map(|r| part.made_by(r));
    let block = Block::new("surface.blend@1")
        .give("a", &[&solids[0]])
        .give("b", &[&solids[1]])
        .give("support_a", &[&solids[2]])
        .give("support_b", &[&solids[3]]);
    same(&block.solid("surface"), &command);
}
