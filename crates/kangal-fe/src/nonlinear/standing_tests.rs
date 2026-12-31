// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bodies, holds and contacts that come and go. Two bars in a line, 1000 mm
//! and 100 mm² each, E 200 000, between two walls: what the second carries is
//! told by springs of 20 000 N/mm by hand.

use super::test_parts::*;
use super::{run_on, Ending, Holds, Law, LoadSet, Outcome, Paused, Stage, Study, There, Watch};
use crate::conditions::Supports;
use crate::coupling::{Contact, ContactLaw, FaceRef, Model, Tie, TieKind};
use crate::Problem;
use kangal_field::Mesh;

const LONG: f64 = 1000.0;
const AREA: f64 = 100.0;
const SOFT: f64 = 200_000.0;
/// Moves the end of one bar by 1 mm.
const PULL: f64 = SOFT * AREA / LONG;

fn bar(from: f64) -> Mesh {
    let along = move |[x, y, z]: [f64; 3]| [from + x, y, z];
    block([LONG, 10.0, 10.0], [4, 1, 1], false, along)
}

/// Free to grow across, held at `end`.
fn guided(mesh: &Mesh, end: &str) -> Problem {
    let mut problem = empty();
    hold(&mut problem, mesh, end, 0, 0.0);
    hold(&mut problem, mesh, "y0", 1, 0.0);
    hold(&mut problem, mesh, "z0", 2, 0.0);
    problem
}

/// Both bars, the force at the end of the first.
fn two(joined: bool) -> Model {
    let (one, other) = (bar(0.0), bar(LONG));
    let mut first = guided(&one, "x0");
    force_on(&mut first, &one, "x1", [PULL, 0.0, 0.0]);
    let second = guided(&other, "x1");
    let mut model = Model::default();
    let i = model.body("First", one, first);
    let j = model.body("Second", other, second);
    let [a, b] = [FaceRef::new(i, "x1"), FaceRef::new(j, "x0")];
    if joined {
        model.ties.push(Tie::new("Joint", a, b, TieKind::Sliding));
    } else {
        model
            .contacts
            .push(Contact::new("Joint", a, b, ContactLaw::Smooth));
    }
    model
}

fn law() -> Law {
    Law::Elastic {
        young: SOFT,
        poisson: 0.0,
    }
}

fn stage(name: &str, loads: [f64; 2], there: usize) -> Stage {
    Stage {
        loads: loads.to_vec(),
        there,
        pause: true,
        ..Stage::all(name, 2, 0.0)
    }
}

fn alone() -> There {
    There {
        bodies: vec![true, false],
        ..There::default()
    }
}

/// The second bar comes when the first is pulled, and goes at the end.
fn staged(model: &Model, large: bool) -> Study<'_> {
    let cold = LoadSet {
        free_strain: vec![0.0, -1.2e-3],
        ..LoadSet::default()
    };
    let mut study = Study {
        large,
        loads: vec![LoadSet::of_model(model), cold],
        there: vec![alone(), There::default()],
        stages: vec![
            stage("Pull", [1.0, 0.0], 0),
            stage("Join", [1.0, 0.0], 1),
            stage("More", [1.5, 0.0], 1),
            stage("Off", [0.0, 0.0], 1),
            stage("Cold", [0.0, 1.0], 1),
            stage("Alone", [0.0, 1.0], 0),
        ],
        ..Study::new(model, vec![law(), law()])
    };
    watch_node(&mut study, [LONG, 0.0, 0.0]);
    study
}

/// At the end of kept step `k`: the way of the joint and the stress along each
/// bar in its middle.
fn state(model: &Model, out: &Outcome, k: usize) -> [f64; 3] {
    let kept = &out.kept[k];
    let middle = |b: usize| {
        let at = LONG * (b as f64 + 0.5);
        kept.bodies[b].stress[nearest(&model.bodies[b].mesh, [at, 0.0, 0.0]) as usize][0]
    };
    [
        out.history[kept.history].watched[0][0],
        middle(0),
        middle(1),
    ]
}

/// The way of the joint, and the stress of the first and the second bar.
const WANTED: [[f64; 3]; 6] = [
    [1.0, 200.0, 0.0],
    [1.0, 200.0, 0.0],
    [1.25, 250.0, -50.0],
    [0.5, 100.0, 100.0],
    [1.1, 220.0, 220.0],
    [0.0, 0.0, 0.0],
];

fn holds(got: [f64; 3], want: [f64; 3], part: f64, what: &str) {
    for ((g, w), whole) in got.iter().zip(want).zip([1.0, 200.0, 200.0]) {
        assert!(
            (g - w).abs() <= part * whole,
            "{what}: {got:?} is not {want:?}"
        );
    }
}

#[test]
fn a_bar_that_comes_later_has_its_own_beginning() {
    let model = two(true);
    for (large, part) in [(false, 1e-5), (true, 4e-3)] {
        let study = staged(&model, large);
        let out = compute(&study);
        assert_eq!(out.ending, Ending::Complete);
        assert_eq!(out.kept.len(), 6);
        for (k, want) in WANTED.into_iter().enumerate() {
            holds(state(&model, &out, k), want, part, &study.stages[k].name);
        }
        let work = |h: &super::HistoryPoint| h.quality.balance;
        // A step that only looks again is measured by the whole way, not by itself.
        let worst = kangal_field::largest(out.history.iter().map(work));
        assert!(worst < 1e-3, "{worst}");
    }
}

/// Bodies that come free of stress at another strain than that of their
/// place: a bead that comes hot shrinks at once.
#[test]
fn a_bar_can_come_with_a_strain_of_its_own() {
    let model = two(true);
    let mut study = staged(&model, false);
    let hot = There {
        free_at: vec![None, Some(1.2e-3)],
        ..There::default()
    };
    study.there.push(hot);
    study.stages = vec![stage("Pull", [1.0, 0.0], 0), stage("Bead", [0.0, 0.0], 2)];
    let out = compute(&study);
    assert_eq!(out.ending, Ending::Complete);
    // As "Cold" above.
    holds(state(&model, &out, 1), WANTED[4], 1e-5, "bead");
}

fn on(study: &Study, from: Option<&Paused>) -> Outcome {
    let mut watch = Watch {
        progress: &mut |_| true,
        stopped: &|| false,
        memory: usize::MAX,
    };
    run_on(study, from, &mut watch).unwrap()
}

/// Stopped before, at and after a change, and gone on from the bytes: the
/// last digit is the same.
#[test]
fn a_changing_model_goes_on_as_if_never_stopped() {
    let model = two(true);
    for large in [false, true] {
        let study = staged(&model, large);
        let whole = compute(&study);
        for stop in 1..study.stages.len() {
            let mut half = study.clone();
            half.stages.truncate(stop);
            let kept = compute(&half).paused.unwrap();
            assert_eq!(kept.stages, stop);
            let bytes = kept.to_bytes();
            let back = Paused::from_bytes(&bytes).unwrap();
            assert!(back == kept);
            let rest = on(&study, Some(&back));
            let ends = [&whole, &rest].map(|o| o.history.last().unwrap().watched[0]);
            assert_eq!(ends[0], ends[1], "stopped after {stop}, large {large}");
            assert_eq!(rest.kept.len(), study.stages.len() - stop);
        }
    }
}

/// A clamp set at the end of a bar that is pulled holds it there; taken away
/// it lets it go.
#[test]
fn a_hold_keeps_the_place_it_finds() {
    let mesh = bar(0.0);
    let mut problem = guided(&mesh, "x0");
    force_on(&mut problem, &mesh, "x1", [PULL, 0.0, 0.0]);
    let mut end = Supports::default();
    for (n, _) in (0u32..).zip(&mesh.nodes).filter(|(_, p)| p[0] == LONG) {
        end.hold(n, [1.0, 0.0, 0.0], 0.0).unwrap();
    }
    let model = one(mesh, problem);
    let clamped = There {
        holds: vec![Holds {
            supports: end,
            ..Holds::default()
        }],
        ..There::default()
    };
    let mut study = Study::new(&model, vec![law()]);
    study.there = vec![There::default(), clamped];
    let stage = |load: f64, there: usize| Stage {
        there,
        ..Stage::all("Stage", 1, load)
    };
    study.stages = vec![stage(1.0, 0), stage(0.0, 1), stage(0.0, 0)];
    watch_node(&mut study, [LONG, 0.0, 0.0]);
    let out = compute(&study);
    assert_eq!(out.ending, Ending::Complete);
    let end = |k: usize| out.history[out.kept[k].history].watched[0][0];
    close(end(0), 1.0, 1e-6, "pulled");
    close(end(1), 1.0, 1e-6, "held");
    let pull: f64 = (out.kept[1].bodies[0].reaction.chunks_exact(3))
        .zip(&model.bodies[0].mesh.nodes)
        .filter(|(_, p)| p[0] == LONG)
        .map(|(f, _)| f[0])
        .sum();
    close(pull, PULL, 1e-6, "the clamp carries it");
    assert!(end(2).abs() < 1e-6, "{} is let go", end(2));
}

/// Faces that begin to touch when they are in each other by 1 mm are pressed
/// apart bit by bit: then both bars share the load.
#[test]
fn a_contact_can_be_switched_on() {
    let model = two(false);
    let parted = There {
        contacts: vec![false],
        ..There::default()
    };
    let mut study = Study::new(&model, vec![law(), law()]);
    study.there = vec![parted, There::default()];
    let stage = |there: usize| Stage {
        there,
        ..Stage::all("Stage", 1, 1.0)
    };
    study.stages = vec![stage(0), stage(1), stage(0)];
    watch_node(&mut study, [LONG, 0.0, 0.0]);
    let out = compute(&study);
    assert_eq!(out.ending, Ending::Complete);
    let end = |k: usize| out.history[out.kept[k].history].watched[0][0];
    close(end(0), 1.0, 1e-6, "past each other");
    close(end(1), 0.5, 2e-3, "shared");
    close(end(2), 1.0, 2e-3, "past each other again");
}

#[test]
fn what_does_not_fit_is_refused() {
    let model = two(true);
    let mut study = staged(&model, false);
    study.stages[1].there = 7;
    let mut watch = Watch {
        progress: &mut |_| true,
        stopped: &|| false,
        memory: usize::MAX,
    };
    assert!(run_on(&study, None, &mut watch).is_err());
    // A change that is not at its end.
    let mut study = staged(&model, false);
    study.stages[1].comes = 0.5;
    study.stages.truncate(2);
    assert!(run_on(&study, None, &mut watch).is_err());
}
