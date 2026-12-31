// SPDX-License-Identifier: AGPL-3.0-or-later
//! Packages with a real library in them, run in a real process: what a model
//! gives by the calls of both versions, and what happens when it does not
//! come back or takes its process with it. The library is
//! `examples/test_models.rs`, which `cargo test -p kangal-packed`
//! builds before the tests (with `--test foreign` alone it does not: add
//! `--examples`).
#![cfg(not(target_arch = "wasm32"))]

use kangal_packed::alone::{Course, Given, Run};
use kangal_packed::description::{self, Version};
use kangal_packed::{pack, platform, worker, Package, PackedError};
use kangal_simjob::{Launch, Program};
use std::path::PathBuf;
use std::time::Duration;

const LIBRARY: &str = "kangal_packed_test_models";

/// The library beside this test program.
fn library() -> Vec<u8> {
    let own = std::env::current_exe().unwrap();
    let folder = own.parent().unwrap().parent().unwrap().join("examples");
    let (before, after) = (std::env::consts::DLL_PREFIX, std::env::consts::DLL_SUFFIX);
    std::fs::read(folder.join(format!("{before}{LIBRARY}{after}"))).unwrap()
}

fn text(version: Version, token: &str) -> String {
    let real = |name: &str, r: u32, role: &str, start: &str| match version {
        Version::Two => format!(
            r#"<ScalarVariable name="{name}" valueReference="{r}" causality="{role}" initial="exact"
              {}><Real start="{start}"/></ScalarVariable>"#,
            if role == "parameter" {
                r#"variability="fixed""#
            } else {
                ""
            }
        ),
        Version::Three => format!(
            r#"<Float64 name="{name}" valueReference="{r}" causality="{role}" start="{start}"
              {}/>"#,
            if role == "parameter" {
                r#"variability="fixed""#
            } else {
                r#"initial="exact""#
            }
        ),
    };
    let values = [
        real("x", 0, "output", "1"),
        real("v", 1, "output", "0"),
        real("k", 2, "parameter", "1"),
        real("e", 3, "parameter", "0.7"),
    ]
    .concat();
    let (number, key, count) = match version {
        Version::Two => (
            "2.0",
            "guid",
            r#"<ScalarVariable name="n" valueReference="4" causality="output" variability="discrete"><Integer/></ScalarVariable>"#,
        ),
        Version::Three => (
            "3.0",
            "instantiationToken",
            r#"<Int32 name="n" valueReference="4" causality="output"/>"#,
        ),
    };
    format!(
        r#"<fmiModelDescription fmiVersion="{number}" modelName="Test" {key}="{token}">
        <CoSimulation modelIdentifier="{LIBRARY}" canHandleVariableCommunicationStepSize="true"/>
        <ModelVariables>{values}{count}</ModelVariables><ModelStructure/></fmiModelDescription>"#
    )
}

/// The package on the disk, gone after the test.
struct File(PathBuf, String);

impl File {
    fn new(version: Version, token: &str) -> File {
        let of = description::read(&text(version, token)).unwrap();
        let here = platform::here(version).expect("a system the standard has a name for");
        let data = [("a.txt".to_owned(), b"data".to_vec())];
        let bytes = pack(&of, &[(here, library())], &data).unwrap();
        let hash = Package::read(bytes.clone()).unwrap().hash;
        let name = format!("packed-{}-{version:?}-{token}.fmu", std::process::id());
        let path = std::env::temp_dir().join(name);
        std::fs::write(&path, bytes).unwrap();
        File(path, hash)
    }

    fn run(&self, stop: f64, step: f64) -> Result<(Course, Vec<String>), PackedError> {
        self.run_with(stop, step, Vec::new(), &self.1)
    }

    fn run_with(
        &self,
        stop: f64,
        step: f64,
        given: Vec<Given>,
        allowed: &str,
    ) -> Result<(Course, Vec<String>), PackedError> {
        let program = Program::at(env!("CARGO_BIN_EXE_kangal-packed-test-worker"));
        let asked = Run {
            stop: Some(stop),
            step: Some(step),
            given,
            ..Run::default()
        };
        let patience = Duration::from_secs(2);
        let launch = Launch::Process(program);
        worker::run(&self.0, allowed, asked, patience, launch, &mut |_| true)
    }
}

impl Drop for File {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// The package for a version this system has a name in; 2.0 has fewer.
fn both(token: &str) -> Vec<File> {
    [Version::Two, Version::Three]
        .into_iter()
        .filter(|v| platform::here(*v).is_some())
        .map(|v| File::new(v, token))
        .collect()
}

#[test]
fn a_decay_comes_out_as_its_inner_steps_make_it() {
    for file in both("decay") {
        for step in [0.1, 0.5, 10.0] {
            let (course, _) = file.run(10.0, step).unwrap();
            assert_eq!(course.names, ["x", "v", "n"]);
            let last = course.values.last().unwrap()[0];
            assert!((last - 0.9f64.powi(100)).abs() < 1e-15, "{step}: {last}");
            assert_eq!(course.values[0][0], 1.0);
        }
        // Twice as quick: 0.8 a step.
        let k = Given {
            name: "k".into(),
            points: vec![[0.0, 2.0]],
        };
        let (course, _) = file.run_with(1.0, 0.1, vec![k], &file.1).unwrap();
        let last = course.values.last().unwrap()[0];
        assert!((last - 0.8f64.powi(10)).abs() < 1e-14, "{last}");
    }
}

/// Values worked out apart from the published source of this model. Off by
/// one step between time and value, they would not be met.
#[test]
fn a_ball_is_where_it_should_be_at_each_time() {
    let expected = [
        (0.5, 0.135601, 2.649681),
        (1.0, 0.236644, -2.255319),
        (2.0, 0.054889, -0.352545),
        (3.0, 0.0, 0.0),
    ];
    for file in both("ball") {
        let g = Given {
            name: "k".into(),
            points: vec![[0.0, -9.81]],
        };
        let (course, _) = file.run_with(3.0, 0.1, vec![g], &file.1).unwrap();
        for (t, h, v) in expected {
            let at = course.times.iter().position(|x| (x - t).abs() < 1e-9);
            let row = &course.values[at.unwrap()];
            assert!((row[0] - h).abs() < 1e-5, "h at {t}: {}", row[0]);
            assert!((row[1] - v).abs() < 1e-5, "v at {t}: {}", row[1]);
        }
    }
}

#[test]
fn a_model_that_wants_the_end_gets_it() {
    for file in both("stair") {
        let (course, _) = file.run(20.0, 0.5).unwrap();
        assert!(course.ended);
        assert!((course.times.last().unwrap() - 9.0).abs() < 1e-9);
        assert_eq!(course.values.last().unwrap()[2], 10.0);
    }
}

#[test]
fn a_model_that_fails_takes_only_its_own_process() {
    for (token, expected) in [("deaf", "did not answer"), ("crash", "ended unexpectedly")] {
        for file in both(token) {
            let why = file.run(1.0, 0.5).unwrap_err().to_string();
            assert!(why.contains(expected), "{token}: {why}");
        }
    }
    for file in both("another token") {
        let why = file.run(1.0, 0.5).unwrap_err().to_string();
        assert!(why.contains("does not start"), "{why}");
    }
}

#[test]
fn only_the_file_that_was_allowed_is_run() {
    for file in both("decay") {
        let other = "0".repeat(64);
        let why = file.run_with(1.0, 0.1, Vec::new(), &other).unwrap_err();
        assert!(why.to_string().contains("not the one that was allowed"));
    }
}

#[test]
fn a_package_for_other_systems_says_for_which() {
    let of = description::read(&text(Version::Three, "decay")).unwrap();
    let bytes = pack(&of, &[("riscv64-linux", b"x".to_vec())], &[]).unwrap();
    let why = Package::read(bytes).unwrap().library().unwrap_err();
    assert!(why.to_string().contains("only for riscv64-linux"), "{why}");
    let none = Package::read(pack(&of, &[], &[]).unwrap()).unwrap();
    assert!(none.library().unwrap_err().to_string().contains("sources"));
}
