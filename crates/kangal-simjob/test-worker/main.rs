// SPDX-License-Identifier: AGPL-3.0-or-later
//! The program that `tests/process.rs` starts: a worker for the test jobs,
//! a program that is no worker, or a program that has a worker itself and
//! can be ended from outside.

#[cfg(not(target_arch = "wasm32"))]
#[allow(dead_code)]
mod jobs;
#[cfg(not(target_arch = "wasm32"))]
#[allow(dead_code)]
mod tries;

#[cfg(not(target_arch = "wasm32"))]
fn main() -> std::process::ExitCode {
    use std::process::ExitCode;

    use jobs::{Act, Trouble};
    use kangal_simjob::{serve_if_asked, HeatedRod, Launch, Program, Registry, Room, Runner};

    let args: Vec<String> = std::env::args().skip(1).collect();
    // The worker's argument and its folder come before those of the test.
    match args.get(2).map(String::as_str) {
        Some("garbage") => {
            println!("Welcome to another program");
            std::thread::sleep(std::time::Duration::from_secs(60));
            return ExitCode::SUCCESS;
        }
        Some("nothing") => return ExitCode::SUCCESS,
        _ => {}
    }
    let jobs = Registry::new()
        .with::<HeatedRod>()
        .with::<Trouble>()
        .with::<tries::Tries>();
    let jobs = match args.iter().any(|a| a == "only-in-a-room") {
        true => jobs.only_in_a_room(),
        false => jobs,
    };
    if let Some(code) = serve_if_asked(&jobs) {
        return code;
    }
    // `parent FOLDER PULSE`: runs a job that never ends; `closed-parent`: in a
    // closed room.
    if let [mode, folder, pulse] = &args[..] {
        let own = Program::this().folder(folder);
        let program = match mode.as_str() {
            "parent" => Some(own),
            "closed-parent" => Some(own.closed(Room {
                memory: 1 << 30,
                time: std::time::Duration::from_secs(60),
                threads: 1,
            })),
            _ => None,
        };
        if let Some(program) = program {
            let runner = Runner::new(Launch::Process(program));
            let job = Trouble {
                act: Act::Deaf,
                pulse: Some(pulse.clone()),
            };
            let _ = runner.submit(job).wait();
        }
    }
    ExitCode::FAILURE
}

#[cfg(target_arch = "wasm32")]
fn main() {}
