// SPDX-License-Identifier: AGPL-3.0-or-later
//! A model of ours given out, read back and run by its own library in a real
//! process, as another program would. The library is built with this test, as
//! the crate of it is needed by the one under test.
#![cfg(not(target_arch = "wasm32"))]

use kangal_packed::alone::{Given, Run};
use kangal_packed::description::Version;
use kangal_packed::giving::{Kit, Network, Warming};
use kangal_packed::{platform, worker, Package};
use kangal_simjob::{Launch, Program};
use std::time::Duration;

fn known() -> Warming {
    Warming {
        name: "Known network".into(),
        network: Network {
            start: 300.0,
            resistance: vec![1.0, 2.0, 3.0],
            time: vec![0.1, 1.0, 10.0],
        },
        most_power: 2.0,
        text: String::new(),
        author: String::new(),
        license: String::new(),
        tool: "Tests".into(),
        length: 1.0,
    }
}

/// `1 (1 - e^-10) + 2 (1 - e^-1) + 3 (1 - e^-0.1)` K after 1 s of 1 W.
fn exact() -> f64 {
    6.0 - (-10f64).exp() - 2.0 * (-1f64).exp() - 3.0 * (-0.1f64).exp()
}

#[test]
fn our_own_model_comes_back_with_its_known_rise() {
    assert!((exact() - 2.549683).abs() < 5e-7);
    let kit = Kit::at_hand();
    assert_eq!(kit.libraries.len(), 1, "the library built with this test");
    for version in [Version::Two, Version::Three] {
        if platform::here(version).is_none() {
            continue;
        }
        let bytes = known().packed(version, &kit).unwrap();
        let hash = Package::read(bytes.clone()).unwrap().hash;
        let name = format!("given-out-{}-{version:?}.fmu", std::process::id());
        let path = std::env::temp_dir().join(name);
        std::fs::write(&path, bytes).unwrap();
        // The last of 28 steps of 0.037 s is shorter.
        for step in [1.0, 0.1, 0.037] {
            let given = |name: &str, v: f64| Given {
                name: name.into(),
                points: vec![[0.0, v]],
            };
            let asked = Run {
                stop: Some(1.0),
                step: Some(step),
                given: vec![given("power", 1.0), given("start", 280.0)],
                ..Run::default()
            };
            let program = Program::at(env!("CARGO_BIN_EXE_kangal-packed-test-worker"));
            let launch = Launch::Process(program);
            let patience = Duration::from_secs(20);
            let ran = worker::run(&path, &hash, asked, patience, launch, &mut |_| true);
            let (course, _) = ran.unwrap();
            assert_eq!(course.names, ["rise", "temperature"]);
            assert_eq!(course.values[0], [0.0, 280.0]);
            let last = course.values.last().unwrap();
            assert!(
                (last[0] - exact()).abs() < 1e-12,
                "{version:?} {step}: {last:?}"
            );
            assert!((last[1] - 280.0 - exact()).abs() < 1e-12);
        }
        let _ = std::fs::remove_file(&path);
    }
}
