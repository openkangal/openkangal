// SPDX-License-Identifier: AGPL-3.0-or-later
//! A bracket whose thickness is changed until its stress and its mass keep
//! their limits. Design and analysis are two documents, each a small stand-in
//! for the real one: the design has dimensions and may fail to update, the
//! analysis knows its load and counts how often it was computed.

mod common;

use common::Drawn;
use kangal_artisan::{CancelToken, NodeId, PortRef, Value};
use kangal_loop::*;
use std::collections::BTreeMap;
use std::f64::consts::PI;

const WIDTH: f64 = 40.0;
/// Of the wall and of the foot, outside.
const LEGS: [f64; 2] = [60.0, 50.0];
const HOLE: f64 = 9.0;
const DENSITY: f64 = 7.85e-6;
const STRESS: f64 = 150.0;
const MASS: f64 = 0.3;

/// The dimensions of the part.
#[derive(Clone)]
struct Design(BTreeMap<String, f64>);

/// What updating the part gives.
struct Shape {
    thickness: f64,
    fillet: f64,
}

impl Design {
    fn new(thickness: f64, fillet: f64) -> Design {
        let all = [("thickness", thickness), ("fillet", fillet)];
        Design(all.map(|(n, v)| (n.to_owned(), v)).into())
    }

    fn update(&self) -> Result<Shape, String> {
        let shape = Shape {
            thickness: self.0["thickness"],
            fillet: self.0["fillet"],
        };
        // The fillet ends before the holes of the foot.
        if shape.fillet > LEGS[1] - 20.0 - shape.thickness {
            return Err("Edge Fillet.1: the radius is too large".into());
        }
        Ok(shape)
    }
}

struct Analysis {
    /// N, at `arm` mm from the corner.
    force: f64,
    arm: f64,
    solved: usize,
}

impl Analysis {
    /// Bending of the wall with the peak at the fillet.
    fn stress(&self, s: &Shape) -> f64 {
        let bending = 6.0 * self.force * self.arm / (WIDTH * s.thickness.powi(2));
        bending * (1.0 + 0.25 * (s.thickness / s.fillet).sqrt())
    }

    fn mass(&self, s: &Shape) -> f64 {
        let t = s.thickness;
        let section = t * (LEGS[0] + LEGS[1] - t) + (1.0 - PI / 4.0) * s.fillet.powi(2);
        let holes = 2.0 * PI / 4.0 * HOLE.powi(2) * t;
        DENSITY * (section * WIDTH - holes)
    }

    fn deflection(&self, s: &Shape) -> f64 {
        let inertia = WIDTH * s.thickness.powi(3) / 12.0;
        self.force * self.arm.powi(3) / (3.0 * 210_000.0 * inertia)
    }

    fn solve(&mut self, s: &Shape) -> BTreeMap<&'static str, f64> {
        self.solved += 1;
        [
            ("stress", self.stress(s)),
            ("mass", self.mass(s)),
            ("deflection", self.deflection(s)),
        ]
        .into()
    }
}

/// The two open documents.
struct Documents {
    design: Design,
    analysis: Analysis,
    /// So many designs from the second on run out of time.
    slow: usize,
    late: Option<String>,
    /// So many designs were asked for.
    tried: usize,
}

impl Documents {
    fn new() -> Documents {
        Documents {
            design: Design::new(4.0, 4.0),
            analysis: Analysis {
                force: 1200.0,
                arm: 50.0,
                solved: 0,
            },
            slow: 0,
            late: None,
            tried: 0,
        }
    }
}

impl World for Documents {
    fn now(&self, of: &str) -> Result<f64, String> {
        let own = self.design.0.get(of).copied();
        own.ok_or_else(|| format!("the part has no {of}"))
    }

    fn stamp(&self, varied: &[String]) -> u64 {
        let others = self.design.0.iter().filter(|(n, _)| !varied.contains(n));
        let own = [self.analysis.force, self.analysis.arm];
        let all = others.map(|(_, v)| *v).chain(own);
        all.fold(7, |h, v| (h ^ v.to_bits()).wrapping_mul(0x100_0000_01b3))
    }

    fn compute(
        &mut self,
        settings: &[Setting],
        asks: &[Ask],
        _cancel: &CancelToken,
    ) -> Result<Answers, String> {
        let mut trial = self.design.clone();
        for s in settings {
            trial.0.insert(s.of.clone(), s.value);
        }
        self.late = None;
        self.tried += 1;
        let shape = trial.update()?;
        if self.analysis.solved > 0 && self.slow > 0 {
            self.slow -= 1;
            self.late = Some("Graph.1: no time left".into());
            return Err("Graph.1: no time left".into());
        }
        let found = self.analysis.solve(&shape);
        let answer = |ask: &Ask| {
            let name = ask.options["number"].to_string();
            let value = found.get(name.as_str()).map(|v| vec![Value::Number(*v)]);
            value.ok_or_else(|| format!("the case gives no {name}"))
        };
        Ok(asks.iter().map(|a| (a.clone(), answer(a))).collect())
    }

    fn unfinished(&self) -> Option<String> {
        self.late.clone()
    }
}

/// The thickness at which a fillet of 4 has the largest stress allowed.
fn wanted() -> f64 {
    let analysis = Documents::new().analysis;
    let (mut thin, mut thick) = (2.0, 25.0);
    for _ in 0..60 {
        let thickness = 0.5 * (thin + thick);
        let shape = Shape {
            thickness,
            fillet: 4.0,
        };
        match analysis.stress(&shape) > STRESS {
            true => thin = thickness,
            false => thick = thickness,
        }
    }
    thick
}

struct Limited {
    drawn: Drawn,
    mass: NodeId,
    /// On stress and mass.
    limits: [NodeId; 2],
}

fn limited() -> Limited {
    let mut drawn = Drawn::new("thickness");
    let mass = drawn.result("mass");
    let stress = drawn.at_most(drawn.stress, STRESS);
    let weight = drawn.at_most(mass, MASS);
    Limited {
        drawn,
        mass,
        limits: [stress, weight],
    }
}

/// The rule: t' = t sqrt(stress / limit), until both limits are kept.
fn by_rule() -> Limited {
    let mut out = limited();
    let d = &mut out.drawn;
    // The rule comes to the limit from below: a hair above it is kept.
    d.set(out.limits[0], "tolerance", Value::Number(0.2));
    let root = d.node("math.sqrt@1");
    d.wire((out.limits[0], "use"), (root, "value"));
    let next = d.node("math.multiply@1");
    d.wire((d.variable, "value"), (next, "a"));
    d.wire((root, "result"), (next, "b"));
    d.feed_back((next, "result"), 4.0);
    let repeat = d.node(REPEAT);
    for limit in out.limits {
        d.wire((limit, "kept"), (repeat, "until"));
    }
    out
}

#[test]
fn the_thickness_changes_until_stress_and_mass_hold() {
    let Limited { drawn, mass, .. } = by_rule();
    let (mut documents, mut history) = (Documents::new(), History::default());
    let end = drawn.run(&mut documents, &mut history, How::All);
    assert_eq!(end, End::Holds);
    let last = history.rounds.last().unwrap();
    let found = last.design[0].1;
    println!("{found} mm in {} rounds", history.rounds.len());
    assert!((found - wanted()).abs() < 2e-3 * wanted(), "{found}");
    assert!(history.rounds.len() <= 6);
    assert_eq!(history.rounds[0].holds, Some(false));
    let weight = last.number(&PortRef::new(mass, "value")).unwrap();
    assert!(weight <= MASS, "{weight}");
    // The design is as it was, until it is given the thickness; then
    // everything found still holds.
    assert_eq!(documents.design.0["thickness"], 4.0);
    documents.design.0.insert("thickness".into(), found);
    let before = documents.analysis.solved;
    assert_eq!(drawn.run(&mut documents, &mut history, How::All), end);
    assert_eq!(documents.analysis.solved, before);
    // Another load: all of it anew.
    documents.analysis.force = 1500.0;
    drawn.run(&mut documents, &mut history, How::All);
    assert!(documents.analysis.solved > before + 1);
    assert!(history.rounds.last().unwrap().design[0].1 > found + 0.5);
}

#[test]
fn limits_that_cannot_hold_together_settle_and_say_so() {
    let Limited {
        mut drawn, limits, ..
    } = by_rule();
    drawn.give(limits[1], "limit", 0.2);
    let mut history = History::default();
    let end = drawn.run(&mut Documents::new(), &mut history, How::All);
    let settled = End::Settled { holds: Some(false) };
    assert_eq!(end, settled);
}

/// Thickness and fillet are free, the mass is to be least.
fn searched(most: i64) -> (Limited, NodeId) {
    let mut out = limited();
    let d = &mut out.drawn;
    let fillet = d.varied("fillet");
    for (node, low, high) in [(d.variable, 3.0, 20.0), (fillet, 1.0, 25.0)] {
        d.set(node, "low", Value::Number(low));
        d.set(node, "high", Value::Number(high));
    }
    let search = d.node(SEARCH);
    d.wire((out.mass, "value"), (search, "least"));
    d.wire((out.limits[0], "use"), (search, "limits"));
    d.set(search, "most", Value::Integer(most));
    (out, search)
}

/// The least mass on a fine grid of what can be made and holds.
fn least_mass() -> f64 {
    let analysis = Documents::new().analysis;
    let mut least = f64::INFINITY;
    for i in 0..=1700 {
        for j in 0..=240 {
            let design = Design::new(3.0 + 0.01 * f64::from(i), 1.0 + 0.1 * f64::from(j));
            let Ok(shape) = design.update() else { continue };
            if analysis.stress(&shape) <= STRESS {
                least = least.min(analysis.mass(&shape));
            }
        }
    }
    least
}

#[test]
fn a_goal_search_finds_the_lightest_bracket() {
    let (out, _) = searched(30);
    let (mut documents, mut history) = (Documents::new(), History::default());
    let end = out.drawn.run(&mut documents, &mut history, How::All);
    assert!(matches!(end, End::Searched | End::Most), "{end:?}");
    let best = history.best.clone().unwrap();
    assert!(best.allowed && best.rounds.len() == 1);
    let round = &history.series()[best.rounds[0]];
    let mass = round.number(&PortRef::new(out.mass, "value")).unwrap();
    let (least, count) = (least_mass(), history.rounds.len());
    println!(
        "{mass} kg, on the grid {least}, {:?}, {count} designs",
        round.design
    );
    assert!(mass < 1.01 * least, "{mass} {least}");
    assert_eq!(round.holds, Some(true));
    let failed = history.rounds.iter().filter(|r| !r.troubles.is_empty());
    assert!(failed.count() > 0, "some fillets are too large");
    assert_eq!(documents.design.0["fillet"], 4.0);
}

#[test]
fn a_search_goes_on_from_what_it_has() {
    let (mut out, search) = searched(10);
    let (mut documents, mut history) = (Documents::new(), History::default());
    let d = &mut out.drawn;
    assert_eq!(d.run(&mut documents, &mut history, How::All), End::Most);
    let first = history.rounds.clone();
    assert_eq!(first.len(), 10);
    // Saved, opened, and more designs allowed.
    let text = serde_json::to_string(&history).unwrap();
    let mut opened: History = serde_json::from_str(&text).unwrap();
    d.set(search, "most", Value::Integer(30));
    d.run(&mut documents, &mut opened, How::All);
    let designs = |all: &[Round]| -> Vec<_> { all.iter().map(|r| r.design.clone()).collect() };
    assert_eq!(designs(&opened.rounds[..10]), designs(&first));
    assert!(opened.rounds.len() > 10);
    let best = opened.best.unwrap();
    let mass = opened.rounds[best.rounds[0]].number(&PortRef::new(out.mass, "value"));
    let least = least_mass();
    assert!(
        best.allowed && mass.unwrap() < 1.01 * least,
        "{mass:?} {least}"
    );
}

/// Designs that ran out of time are no bad ones: they are counted apart,
/// and tried again in their places when the run goes on.
#[test]
fn designs_that_ran_out_of_time_are_tried_again() {
    let (mut out, search) = searched(10);
    let (mut documents, mut history) = (Documents::new(), History::default());
    documents.slow = 3;
    let d = &mut out.drawn;
    d.run(&mut documents, &mut history, How::All);
    let late = |h: &History| -> Vec<usize> {
        let all = h.rounds.iter().enumerate();
        let own = all.filter(|(_, r)| r.troubles.iter().any(|t| t.unfinished));
        own.map(|(n, _)| n).collect()
    };
    let first = history.clone();
    let slow = late(&first);
    assert_eq!(slow.len(), 3);
    assert!(slow.iter().all(|n| first.rounds[*n].holds.is_none()));
    d.set(search, "most", Value::Integer(30));
    d.run(&mut documents, &mut history, How::All);
    assert!(late(&history).is_empty());
    for (n, (now, before)) in history.rounds.iter().zip(&first.rounds).enumerate() {
        assert_eq!(now.design, before.design, "design {n} keeps its place");
    }
    assert!(slow.iter().all(|n| history.rounds[*n].holds.is_some()));
    let best = history.best.clone().unwrap();
    let mass = history.rounds[best.rounds[0]].number(&PortRef::new(out.mass, "value"));
    assert!(best.allowed && mass.unwrap() < 1.01 * least_mass());
    // Nothing changed, and only fillets that are too large have no values:
    // no new design is looked for.
    let count = history.rounds.len();
    let (computed, tried) = (documents.analysis.solved, documents.tried);
    if history.end == Some(End::Searched) {
        let open = history.rounds.iter().filter(|r| r.is_open()).count();
        assert_eq!(d.run(&mut documents, &mut history, How::All), End::Searched);
        assert_eq!(documents.tried, tried + open);
        // Once more, and no third time.
        assert_eq!(d.run(&mut documents, &mut history, How::All), End::Searched);
        assert_eq!(history.rounds.len(), count);
        assert_eq!(documents.tried, tried + open);
        assert_eq!(documents.analysis.solved, computed);
    }
}

#[test]
fn two_goals_give_the_designs_no_other_beats() {
    let (mut out, search) = searched(24);
    let d = &mut out.drawn;
    let deflection = d.result("deflection");
    d.wire((deflection, "value"), (search, "least"));
    let mut history = History::default();
    d.run(&mut Documents::new(), &mut history, How::All);
    let best = history.best.clone().unwrap();
    assert!(best.allowed && best.rounds.len() > 3, "{best:?}");
    let ports = [out.mass, deflection].map(|n| PortRef::new(n, "value"));
    let of = |r: &Round| Some([r.number(&ports[0])?, r.number(&ports[1])?]);
    let allowed = history.series().iter().filter(|r| r.holds == Some(true));
    let all: Vec<[f64; 2]> = allowed.filter_map(of).collect();
    for n in best.rounds {
        let own = of(&history.series()[n]).unwrap();
        let beaten = all.iter().any(|o| o[0] < own[0] && o[1] < own[1]);
        assert!(!beaten, "{own:?}");
    }
}

#[test]
fn a_search_that_cannot_begin_says_why_and_leaves_the_rounds() {
    let (mut out, search) = searched(12);
    let (mut documents, mut history) = (Documents::new(), History::default());
    out.drawn.run(&mut documents, &mut history, How::All);
    let kept = history.clone();
    let mut refusal = |d: &Drawn| {
        let mut runner = Runner::new();
        let cancel = CancelToken::new();
        let (g, b) = (&d.graph, &d.blocks);
        let how = How::All;
        let end = runner.run(
            g,
            b,
            &mut documents,
            &mut history,
            how,
            &mut |_| {},
            &cancel,
        );
        assert_eq!(history.rounds, kept.rounds);
        end.unwrap_err().0
    };
    let d = &mut out.drawn;
    d.set(search, "most", Value::Integer(2));
    assert!(refusal(d).contains("too few points"));
    d.set(search, "most", Value::Integer(12));
    // Every variable has a value of its own.
    let variables: Vec<NodeId> = (d.graph.graph().nodes.iter())
        .filter(|n| n.ty == VARIABLE)
        .map(|n| n.id)
        .collect();
    for v in variables {
        d.give(v, "value", 8.0);
    }
    assert!(refusal(d).contains("nothing to change"));
    d.node(REPEAT);
    assert!(refusal(d).contains("take out"));
}
