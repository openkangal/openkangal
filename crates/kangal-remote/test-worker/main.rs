// SPDX-License-Identifier: AGPL-3.0-or-later
//! The program that `tests/two_programs.rs` starts as a worker.

#[cfg(not(target_arch = "wasm32"))]
fn main() -> std::process::ExitCode {
    use kangal_simjob::{serve_if_asked, HeatedRod, Registry};
    let jobs = Registry::new().with::<HeatedRod>();
    serve_if_asked(&jobs).unwrap_or(std::process::ExitCode::FAILURE)
}

#[cfg(target_arch = "wasm32")]
fn main() {}
