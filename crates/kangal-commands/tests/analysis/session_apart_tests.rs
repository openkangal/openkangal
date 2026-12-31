// SPDX-License-Identifier: AGPL-3.0-or-later
//! A study in a process of its own gives what it gives here: everything
//! goes over the border as bytes and back, and the numbers are the same to
//! the last digit (docs/design/simulation-jobs.md, "A study in the worker").

use crate::analysis::ItemId;
use crate::analysis_source::Source;
use crate::analysis_state::stamp;
use crate::bars::{analysis_of, clamp, push_down, Made};
use crate::border::{over_the_border, watched};
use crate::static_case_tests::{bracket_and_analysis, set_up, solve};
use crate::workspace::Workspace;
use kangal_analysis::Meshed;
use kangal_commands::analysis_apart::{Given, StudyJob};
use kangal_simjob::{run_in_place, Decoder, Encoder, ErrorKind, Job};
use std::sync::Arc;

type Kept = Vec<(String, Arc<Meshed>)>;

fn job(ws: &Workspace, meshes: Kept) -> (ItemId, StudyJob) {
    let (a, source) = (ws.cx.doc.analysis().unwrap(), &ws.cx.analysis.source);
    let (study, source) = (&a.studies[0], source.as_ref().unwrap());
    let given = Given {
        meshes,
        ..Given::default()
    };
    let job = StudyJob::new(a, study, source, &ws.cx.options, given);
    (study.id, job)
}

/// What the program itself computed, against what comes over the border:
/// first without a mesh, then with the one that came back.
fn assert_same(ws: &mut Workspace) {
    solve(ws);
    let (id, first) = job(ws, Vec::new());
    let first = over_the_border(first).unwrap();
    assert!(!first.meshes.is_empty(), "the meshes come back to be kept");
    let (_, again) = job(ws, first.meshes.clone());
    let again = over_the_border(again).unwrap();
    assert!(again.meshes.is_empty(), "none is made a second time");
    let own = ws.cx.doc.analysis().unwrap().study(id).unwrap();
    let fields = &ws.cx.analysis.results[&id].1;
    for answer in [first, again] {
        let (solution, given) = answer.outcome.expect("a solution");
        assert_eq!(Some(&solution), own.solution.as_ref());
        assert!(given == *fields, "the fields differ");
    }
}

#[test]
fn a_part_gives_the_same_apart() {
    let (mut ws, ..) = bracket_and_analysis(true);
    set_up(&mut ws, 0.5);
    assert_same(&mut ws);
}

/// Components that were moved, with names and materials of their own parts.
#[test]
fn a_product_gives_the_same_apart() {
    let mut ws = analysis_of(Made::TwoComponents);
    clamp(&mut ws);
    push_down(&mut ws, 100.0);
    assert_same(&mut ws);
}

/// Without a restraint the reason comes back in the words it has here.
#[test]
fn a_failure_comes_back_in_words() {
    let mut ws = analysis_of(Made::OneBody);
    push_down(&mut ws, 100.0);
    let answer = over_the_border(job(&ws, Vec::new()).1).unwrap();
    let why = answer.outcome.expect_err("it can move freely");
    assert!(!why.is_limit);
    assert!(!why.text.is_empty());
}

/// The part comes back with the same stamps; half of it is an error.
#[test]
fn the_part_comes_back() {
    let (ws, ..) = bracket_and_analysis(true);
    let source = ws.cx.analysis.source.as_ref().unwrap();
    let bytes = source.to_bytes().unwrap();
    let back = Source::from_bytes(&bytes).unwrap();
    let a = ws.cx.doc.analysis().unwrap();
    let of = |s: &Source| stamp(a, &a.studies[0], s);
    assert_eq!(of(&back), of(source));
    assert!(Source::from_bytes(&bytes[..bytes.len() - 1]).is_err());
}

/// A worker that comes to another stamp than the program did misses
/// something the study depends on: it refuses, and the study is computed
/// here.
#[test]
fn a_study_that_is_another_one_there_is_refused() {
    let (ws, ..) = bracket_and_analysis(true);
    let a = ws.cx.doc.analysis().unwrap();
    let source = ws.cx.analysis.source.as_ref().unwrap();
    let own = stamp(a, &a.studies[0], source).into_bytes();
    let mut there = Encoder::new();
    job(&ws, Vec::new()).1.encode(&mut there).unwrap();
    let mut there = there.finish();
    let at = there.windows(own.len()).position(|w| w == own);
    there[at.expect("the stamp goes along")] ^= 1;
    let job = StudyJob::decode(&mut Decoder::new(&there)).unwrap();
    let why = run_in_place(job, &mut |_| true).err().expect("refused");
    assert_eq!(why.kind, ErrorKind::Refused);
}

/// The plies of a layup go along.
#[test]
fn plies_go_over_the_border() {
    watched(
        1,
        crate::plies_in_study_tests::a_study_takes_the_plies_of_a_part,
    );
}

/// So do the solutions other studies give, with the course a load follows.
#[test]
fn what_others_give_goes_over_the_border() {
    // Two studies: the flow network, and the heat whose load follows it.
    watched(
        2,
        crate::network_courses_tests::a_face_has_the_temperature_of_a_point_at_a_moment,
    );
}

/// And the design itself, whose dimensions the study tries.
#[test]
fn a_design_that_is_tried_goes_over_the_border() {
    watched(
        2,
        crate::adjoint_tests::the_deflection_of_a_bar_follows_its_height,
    );
}
