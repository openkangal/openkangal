// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use crate::{look, BlockError, Task, Times};
use kangal_artisan::{GraphDoc, NodeId, PortRef};
use kangal_packed::together::{Member, Went};
use kangal_packed::PackedError;

struct Drawn(GraphDoc);

impl Drawn {
    fn block(&mut self, ty: &str, options: &[(&str, Value)]) -> NodeId {
        let g = &mut self.0.graph;
        let id = g.add_node(registry(), ty).unwrap();
        for (name, v) in options {
            g.set_option(registry(), id, name, v.clone()).unwrap();
        }
        id
    }

    fn wire(&mut self, a: (NodeId, &str), b: (NodeId, &str)) -> Result<(), String> {
        let (from, to) = (PortRef::new(a.0, a.1), PortRef::new(b.0, b.1));
        connect(&mut self.0.graph, from, to)
    }

    fn look(&self, stop: f64, open: Open) -> Result<crate::Looked, BlockError> {
        let times = Times {
            start: 0.0,
            stop,
            longest: None,
            rel: 1e-8,
        };
        look(&self.0, &Task { times }, open, &mut |_| true)
    }
}

fn none(_: &Wanted) -> Result<(Box<dyn Member>, Vec<usize>, Vec<usize>), String> {
    Err("no models here".into())
}

fn number(v: f64) -> Value {
    Value::Number(v)
}

#[test]
fn every_block_can_be_made_as_it_comes_and_fits_its_ports() {
    for s in sorts() {
        let node = kangal_artisan::Node::new(NodeId(1), s.id);
        let given = Given {
            node: &node,
            sort: s,
            name: s.title,
        };
        let part = (s.make)(&given).unwrap_or_else(|e| panic!("{}: {e}", s.id));
        assert_eq!(part.inputs(), s.takes.len(), "{}", s.id);
        assert!(part.outputs() >= s.gives.len(), "{}", s.id);
        let own: Vec<Domain> = match s.joints {
            Joints::None => Vec::new(),
            Joints::One(d) => vec![d],
            Joints::Two(a, b) => vec![a, b],
        };
        assert_eq!(part.joints(), own, "{}", s.id);
        let def = definition(s);
        for (i, p) in def.inputs.iter().enumerate() {
            let is_new = def.inputs[..i].iter().all(|q| q.name != p.name);
            assert!(is_new && !p.summary.is_empty(), "{} {}", s.id, p.name);
        }
    }
    assert_eq!(registry().defs().count(), sorts().count() + 3);
}

/// A room of 100 J/K at 20 degrees behind 5 W/K, warmed with 400 W by a relay
/// between 39 and 41 degrees.
#[test]
fn a_drawn_loop_is_computed() {
    let mut d = Drawn(GraphDoc::default());
    let room = d.block("time.heat_store@1", &[("capacity", number(100.0))]);
    let wall = d.block("time.heat_path@1", &[("conductance", number(5.0))]);
    let air = d.block("time.temperature@1", &[]);
    let meter = d.block("time.thermometer@1", &[]);
    let relay = d.block(
        "time.relay@1",
        &[
            ("off_below", number(39.0)),
            ("on_above", number(41.0)),
            ("off", number(400.0)),
            ("on", number(0.0)),
        ],
    );
    let heater = d.block("time.heat_source@1", &[]);
    let seen = d.block(LOOK, &[]);
    d.0.layout.names.insert(seen, "Room".into());
    d.wire((room, "heat_on"), (wall, "heat_a")).unwrap();
    d.wire((wall, "heat_b"), (air, "heat")).unwrap();
    d.wire((room, "heat_on"), (meter, "heat")).unwrap();
    d.wire((heater, "heat_on"), (room, "heat")).unwrap();
    d.wire((meter, "temperature"), (relay, "input")).unwrap();
    d.wire((relay, "value"), (heater, "power")).unwrap();
    d.wire((meter, "temperature"), (seen, "input")).unwrap();
    let out = d.look(60.0, &mut none).unwrap();
    assert_eq!(out.names, ["Room"]);
    // It rises towards 100 with 20 s, falls towards 20.
    let (up, down) = (20.0 * (80.0f64 / 59.0).ln(), 20.0 * (21.0f64 / 19.0).ln());
    let times: Vec<f64> = out.ran.moments.iter().map(|m| m.t).collect();
    assert!((times[0] - up).abs() < 1e-5, "{times:?} {up}");
    assert!((times[1] - up - down).abs() < 1e-5, "{times:?} {down}");
    let most = out.ran.lines[0].iter().copied().fold(0.0, f64::max);
    assert!((most - 41.0).abs() < 1e-5, "{most}");
}

#[test]
fn wrong_wires_are_told() {
    let mut d = Drawn(GraphDoc::default());
    let wheel = d.block("time.inertia@1", &[]);
    let mass = d.block("time.mass@1", &[]);
    let one = d.block("time.constant@1", &[]);
    let two = d.block("time.constant@1", &[]);
    let push = d.block("time.torque@1", &[]);
    let why = d.wire((wheel, "shaft_on"), (mass, "rod")).unwrap_err();
    assert!(why.contains("a shaft that turns"), "{why}");
    let why = d.wire((one, "value"), (wheel, "shaft")).unwrap_err();
    assert!(why.contains("a number and a joint"), "{why}");
    d.wire((one, "value"), (push, "torque")).unwrap();
    let why = d.wire((two, "value"), (push, "torque")).unwrap_err();
    assert!(why.contains("takes one number"), "{why}");
    assert!(d.wire((one, "volume"), (push, "torque")).is_err());
    assert!(d.wire((one, "value"), (push, "torque")).is_err());
}

#[test]
fn what_is_missing_is_told_with_the_name_of_the_block() {
    let mut d = Drawn(GraphDoc::default());
    let why = d.look(1.0, &mut none).err().unwrap().to_string();
    assert!(why.contains("Look At"), "{why}");
    let seen = d.block(LOOK, &[]);
    d.0.layout.names.insert(seen, "Speed".into());
    let why = d.look(1.0, &mut none).err().unwrap().to_string();
    assert!(why.contains("Speed") && why.contains("no wire"), "{why}");
    let bad = d.block("time.course@1", &[("rows", Value::Text("0 1; 2".into()))]);
    d.wire((bad, "value"), (seen, "input")).unwrap();
    let why = d.look(1.0, &mut none).err().unwrap().to_string();
    assert!(why.contains("rows is a table"), "{why}");
}

/// `y' = u`, exact over a step in which `u` stands still.
struct Adds {
    u: f64,
    y: f64,
}

impl Member for Adds {
    fn set(&mut self, input: usize, value: f64, _slope: f64) -> Result<(), PackedError> {
        assert_eq!(input, 7);
        self.u = value;
        Ok(())
    }

    fn get(&mut self, output: usize) -> Result<f64, PackedError> {
        assert_eq!(output, 3);
        Ok(self.y)
    }

    fn step(&mut self, _t: f64, h: f64) -> Result<Went, PackedError> {
        self.y += h * self.u;
        Ok(if self.y > 0.95 { Went::Ended } else { Went::On })
    }
}

/// `y' = 1 - y` with `y` a beat old: after k beats of H, 1 - (1 - H)^k.
#[test]
fn a_model_from_elsewhere_goes_on_from_beat_to_beat() {
    let mut d = Drawn(GraphDoc::default());
    let text = |t: &str| Value::Text(t.to_owned());
    let model = d.block(
        PACKED,
        &[
            ("file", text("adds.fmu")),
            ("inputs", text("u")),
            ("outputs", text("y")),
            ("values", text("k = 2")),
            ("beat", number(0.1)),
        ],
    );
    let rest = d.block("time.difference@1", &[]);
    let seen = d.block(LOOK, &[]);
    let one = d.block("time.constant@1", &[]);
    d.wire((model, "y"), (rest, "b")).unwrap();
    d.wire((one, "value"), (rest, "a")).unwrap();
    d.wire((rest, "value"), (model, "u")).unwrap();
    d.wire((model, "y"), (seen, "input")).unwrap();
    assert_eq!(wanted(&d.0.graph), ["adds.fmu"]);
    let mut open = |w: &Wanted| -> Result<(Box<dyn Member>, Vec<usize>, Vec<usize>), String> {
        assert_eq!(w.values, [("k".to_owned(), 2.0)]);
        Ok((Box::new(Adds { u: 0.0, y: 0.0 }), vec![7], vec![3]))
    };
    let out = d.look(1.05, &mut open).unwrap();
    let last = out.ran.lines[0].last().unwrap();
    assert!((last - (1.0 - 0.9f64.powi(10))).abs() < 1e-12, "{last}");
    // 1 - 0.9^29 is the first above 0.95: shown at 2.9 s, and the end.
    let out = d.look(9.0, &mut open).unwrap();
    assert!(out.ran.ended);
    assert!((out.ran.times.last().unwrap() - 2.9).abs() < 1e-9);
    let why = d.look(1.0, &mut none).err().unwrap().to_string();
    assert!(
        why.contains("Packed Model") && why.contains("no models here"),
        "{why}"
    );
}

const PENDULUM: &str = "model Pendulum output Real x(start = 1, fixed = true);
  output Real y(start = 0); Real u, v, l;
equation der(x) = u; der(y) = v; der(u) = -l*x; der(v) = -l*y - 9.81;
  x^2 + y^2 = 1; end Pendulum;";

/// A quarter of a swing from level: there the pull is three times the weight,
/// and it stands on its circle.
#[test]
fn a_pendulum_written_as_equations_swings_in_a_diagram() {
    let text = |t: &str| Value::Text(t.to_owned());
    let mut d = Drawn(GraphDoc::default());
    let options = [("model", text(PENDULUM)), ("outputs", text("l"))];
    let own = d.block("time.equations@1", &options);
    for port in ["x", "y", "l"] {
        let seen = d.block(LOOK, &[]);
        d.wire((own, port), (seen, "input")).unwrap();
    }
    let out = d.look(0.591_960_487, &mut none).unwrap();
    let last: Vec<f64> = out.ran.lines.iter().map(|l| *l.last().unwrap()).collect();
    assert!(last[0].abs() < 1e-5, "{last:?}");
    assert!(
        (last[1] + 1.0).abs() < 1e-9 && (last[2] - 29.43).abs() < 1e-3,
        "{last:?}"
    );

    let broken = [("model", text("model A Real x; end A;"))];
    let own = d.block("time.equations@1", &broken);
    let why = d.look(1.0, &mut none).unwrap_err().to_string();
    assert!(
        why.contains(&own.to_string()) && why.contains("nothing decides x"),
        "{why}"
    );
}

/// A ball that is thrown back with 0.8 of its speed: the second blow comes
/// `2 * 0.8 * sqrt(2 h / g)` after the first.
#[test]
fn a_ball_bounces_by_its_when() {
    let ball = "model Ball output Real h(start = 1); Real v; parameter Real e = 0.5;
      equation der(h) = v; der(v) = -9.81;
      when h <= 0 then reinit(v, -e*pre(v)); end when; end Ball;";
    let text = |t: &str| Value::Text(t.to_owned());
    let mut d = Drawn(GraphDoc::default());
    let options = [("model", text(ball)), ("values", text("e = 0.8"))];
    let own = d.block("time.equations@1", &options);
    let seen = d.block(LOOK, &[]);
    d.wire((own, "h"), (seen, "input")).unwrap();
    let fall = (2.0f64 / 9.81).sqrt();
    // At the top between the first two blows.
    let out = d.look(fall * 1.8, &mut none).unwrap();
    let last = out.ran.lines[0].last().unwrap();
    assert!((last - 0.64).abs() < 1e-6, "{last}");
}

/// The default model warmed by 100 W, seen by a sensor that shows the true
/// course; its resistance begins at 0.3 instead of 0.5.
#[test]
fn a_twin_finds_the_resistance_and_a_system_its_time() {
    let mut d = Drawn(GraphDoc::default());
    let text = |t: &str| Value::Text(t.to_owned());
    let options = [
        ("low", number(0.0)),
        ("high", number(100.0)),
        ("period", number(2000.0)),
    ];
    let heat = d.block("time.pulses@1", &options);
    let real = d.block("time.equations@1", &[]);
    let options = [
        ("find", text("R = 0.3")),
        ("doubt", text("R = 0.3; T = 1")),
        ("missing", text("R = 0.0001; T = 0.01")),
        ("sensors", text("0.05")),
        ("outputs", text("R")),
        ("beat", number(10.0)),
    ];
    let twin = d.block("time.twin@1", &options);
    let seen = d.block(LOOK, &[]);
    let options = [("beat", number(10.0)), ("order", number(1.0))];
    let found = d.block("time.found_system@1", &options);
    for to in [(real, "heat"), (twin, "heat"), (found, "input")] {
        d.wire((heat, "value"), to).unwrap();
    }
    d.wire((real, "T"), (twin, "measured_T")).unwrap();
    d.wire((real, "T"), (found, "output")).unwrap();
    d.wire((twin, "R"), (seen, "input")).unwrap();
    let out = d.look(8000.0, &mut none).unwrap();
    let last = out.ran.lines[0].last().unwrap();
    assert!((last - 0.5).abs() < 2e-3, "{last}");
    assert_eq!(out.ran.lines.len(), 1);
    let own = out.found[0].2.as_ref().unwrap();
    let tau = own.times(10.0)[0].unwrap();
    assert!((tau / 500.0 - 1.0).abs() < 0.02, "{tau}");
}
