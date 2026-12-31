// SPDX-License-Identifier: AGPL-3.0-or-later
//! The program started as the worker of a study
//! (docs/design/simulation-jobs.md, "A study in the worker"): it knows the
//! job, runs it in a process of its own and answers in order.

use kangal_commands::analysis_apart::{Given, StudyJob};
use kangal_core::analysis::Analysis;
use kangal_core::analysis_source::Source;
use kangal_core::options::Options;
use kangal_core::product::{Link, LinkKind};
use kangal_core::session::Session;
use kangal_simjob::{ErrorKind, Launch, Program, Runner};

kangal_commands::install_for_tests!();

#[test]
fn the_program_computes_a_study_as_a_worker() {
    let link = Link {
        id: "0".into(),
        kind: LinkKind::Part,
        name: "Nothing".into(),
        part_number: None,
        path: None,
        revision: None,
        extra: Default::default(),
    };
    let source = Source::of(&Session::new(), link);
    let a = Analysis::with_static_case();
    let study = &a.studies[0];
    let job = StudyJob::new(&a, study, &source, &Options::default(), Given::default());
    let program = Program::at(env!("CARGO_BIN_EXE_openkangal-mcp"));
    let mut stages = 0;
    let answer = Runner::new(Launch::Process(program)).run(job, &mut |now| {
        stages += usize::from(now.stage.is_some());
        true
    });
    // An empty part has nothing to compute on, and the worker says so.
    let why = answer.expect("an answer").outcome.expect_err("no solid");
    assert!(why.text.contains("the solid"), "{}", why.text);

    // A program that is not there is no crash: it is computed in place.
    let job = StudyJob::new(&a, study, &source, &Options::default(), Given::default());
    let program = Program::at("no such program");
    let gone = Runner::new(Launch::Process(program)).run(job, &mut |_| true);
    assert_eq!(gone.err().expect("nothing").kind, ErrorKind::Start);
}
